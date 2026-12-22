#!/usr/bin/env python3
"""LedgerLatch end-to-end demo on Stellar TESTNET (no real funds).

Flow: friendbot-fund a funder, worker, and arbiter -> upload + deploy the
contract, then three latches exercising every settlement path:
  A (milestones): 6 + 4 XLM, checkpoint -> prove milestone 0 -> partial
     release -> prove milestone 1 -> release the rest;
  B (refund): 5 XLM, 90s deadline, expires unproven -> refund to funder;
  C (dispute): 3 XLM with an arbiter, funder raises a dispute -> arbiter
     resolves a 70/30 split between worker and funder.
Prints every transaction hash and writes demo-output.json.

Requires: pip install -r requirements.txt, and the wasm built with
`stellar contract build` (target/wasm32v1-none/release/ledgerlatch.wasm).

Each run deploys a FRESH contract. To protect the recorded demo in
demo-output.json, the script refuses to overwrite an existing output file
unless --force is given; use --out <file> for a rerun.
"""
import argparse
import hashlib
import json
import os
import time

import requests
from stellar_sdk import (
    Asset,
    Keypair,
    Network,
    SorobanServer,
    TransactionBuilder,
    scval,
    xdr,
)
from stellar_sdk.exceptions import AccountNotFoundException
from verify_demo import verify

RPC_URL = "https://soroban-testnet.stellar.org"
PASSPHRASE = Network.TESTNET_NETWORK_PASSPHRASE
WASM_PATH = os.path.join(
    os.path.dirname(__file__), "target/wasm32v1-none/release/ledgerlatch.wasm"
)
KEYS_PATH = os.path.join(os.path.dirname(__file__), "demo-keys.json")
OUT_PATH = os.path.join(os.path.dirname(__file__), "demo-output.json")

server = SorobanServer(RPC_URL)
results = {}


def sha(text: str) -> bytes:
    return hashlib.sha256(text.encode()).digest()


def commitment(inner: bytes) -> bytes:
    """Public commitment. The raw inner digest stays off-chain until reveal."""
    return hashlib.sha256(inner).digest()


def load_or_create_keys():
    """Funder/worker/arbiter testnet keypairs, persisted owner-only.

    Older keys files (pre-arbiter) gain an arbiter entry in place; existing
    secrets are preserved and never printed.
    """
    if os.path.exists(KEYS_PATH):
        # Testnet secrets, but keep them owner-only regardless of umask.
        os.chmod(KEYS_PATH, 0o600)
        try:
            with open(KEYS_PATH) as f:
                data = json.load(f)
            funder = Keypair.from_secret(data["funder"])
            worker = Keypair.from_secret(data["worker"])
            if "arbiter" in data:
                return funder, worker, Keypair.from_secret(data["arbiter"])
        except (ValueError, KeyError) as e:
            raise RuntimeError(
                f"{KEYS_PATH} exists but is not valid demo keys JSON "
                f"({type(e).__name__}); fix or delete it and rerun"
            ) from None
        arbiter = Keypair.random()
        data["arbiter"] = arbiter.secret
        fd = os.open(KEYS_PATH, os.O_WRONLY | os.O_TRUNC, 0o600)
        with os.fdopen(fd, "w") as f:
            json.dump(data, f)
        return funder, worker, arbiter
    funder, worker, arbiter = Keypair.random(), Keypair.random(), Keypair.random()
    fd = os.open(KEYS_PATH, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
    with os.fdopen(fd, "w") as f:
        json.dump(
            {"funder": funder.secret, "worker": worker.secret,
             "arbiter": arbiter.secret},
            f,
        )
    return funder, worker, arbiter


def friendbot_fund(public_key: str):
    r = requests.get(
        "https://friendbot.stellar.org", params={"addr": public_key}, timeout=60
    )
    print(f"  friendbot {public_key[:8]}… -> HTTP {r.status_code}")
    if r.status_code != 200:
        raise RuntimeError(
            f"friendbot funding failed for {public_key}: HTTP {r.status_code}"
        )


def ledger_now() -> int:
    """Latest ledger close time (unix seconds); falls back to local clock."""
    try:
        return int(server.get_latest_ledger().close_time)
    except Exception:
        return int(time.time())


def native_balance(public_key: str) -> str:
    r = requests.get(
        f"https://horizon-testnet.stellar.org/accounts/{public_key}", timeout=60
    )
    r.raise_for_status()
    for b in r.json().get("balances", []):
        if b["asset_type"] == "native":
            return b["balance"]
    return "0"


def preflight(tx):
    """Only retry read-only simulation when the public testnet RPC is busy."""
    for attempt in range(5):
        sim = server.simulate_transaction(tx)
        if not sim.error:
            return sim
        if "queue full" not in sim.error.lower() or attempt == 4:
            raise RuntimeError(f"Simulation failed: {sim.error}")
        time.sleep(2 ** attempt)


def submit(label: str, source: Keypair, build_op) -> object:
    """Build, simulate/prepare, sign, send, poll; return native return value."""
    account = server.load_account(source.public_key)
    tx = (
        TransactionBuilder(account, PASSPHRASE, base_fee=100)
        .set_timeout(120)
    )
    build_op(tx)
    tx = tx.build()
    tx = server.prepare_transaction(tx, preflight(tx))
    # Protocol 23+ permits the resource fee in a fee-bump envelope.
    # Testnet rent for a WASM upload can exceed the inner uint32 fee.
    if tx.transaction.fee > 0xFFFF_FFFF:
        tx.transaction.fee = 0
        tx.sign(source)
        tx = TransactionBuilder.build_fee_bump_transaction(
            source.public_key, 100, tx, PASSPHRASE
        )
    tx.sign(source)
    sent = server.send_transaction(tx)
    if sent.status.value == "ERROR":
        raise RuntimeError(f"{label}: send failed: {sent}")
    resp = server.poll_transaction(sent.hash, max_attempts=60)
    if resp.status.value != "SUCCESS":
        raise RuntimeError(f"{label}: tx {sent.hash} status {resp.status}")
    meta = xdr.TransactionMeta.from_xdr(resp.result_meta_xdr)
    soroban_meta = (meta.v4 or meta.v3).soroban_meta
    value = scval.to_native(soroban_meta.return_value) if soroban_meta else None
    shown = value.hex() if isinstance(value, bytes) else value
    print(f"[{label}] tx={sent.hash} result={shown}")
    results[label] = {"tx_hash": sent.hash, "result": str(shown)}
    return value


def invoke(label, source, contract_id, fn, params):
    return submit(
        label,
        source,
        lambda tx: tx.append_invoke_contract_function_op(contract_id, fn, params),
    )


def milestone_spec(amount: int, commitment: bytes, deadline: int):
    """MilestoneSpec struct SCVal (map with symbol keys, sorted)."""
    return scval.to_struct({
        "amount": scval.to_int128(amount),
        "deadline": scval.to_uint64(deadline),
        "proof_commitment": scval.to_bytes(commitment),
    })


def to_jsonable(value):
    """Convert scval.to_native output to plain JSON-native values.

    Structs arrive as dicts, Vecs as lists, unit enums as ["Released"],
    Option<Address> as an Address or None, BytesN as bytes.
    """
    if isinstance(value, dict):
        return {k: to_jsonable(v) for k, v in value.items()}
    if isinstance(value, (list, tuple)):
        if len(value) == 1 and isinstance(value[0], str):
            return value[0]  # unit enum, e.g. status == ["Released"]
        return [to_jsonable(v) for v in value]
    if isinstance(value, bytes):
        return value.hex()
    if hasattr(value, "address"):  # stellar_sdk Address
        return value.address
    return value


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", default=OUT_PATH,
                        help="output JSON path (default: demo-output.json)")
    parser.add_argument("--force", action="store_true",
                        help="overwrite the output file if it exists")
    args = parser.parse_args()
    if os.path.exists(args.out) and not args.force:
        raise SystemExit(
            f"{args.out} already exists (recorded demo). "
            "Use --out <other-file> for a rerun, or --force to replace it."
        )

    if server.get_network().passphrase != PASSPHRASE:
        raise RuntimeError("Expected Stellar testnet")
    funder, worker, arbiter = load_or_create_keys()
    print(f"funder={funder.public_key}\nworker={worker.public_key}\n"
          f"arbiter={arbiter.public_key}")
    for kp in (funder, worker, arbiter):
        try:
            server.load_account(kp.public_key)
        except AccountNotFoundException:
            friendbot_fund(kp.public_key)
    print(f"balances: funder={native_balance(funder.public_key)} XLM, "
          f"worker={native_balance(worker.public_key)} XLM, "
          f"arbiter={native_balance(arbiter.public_key)} XLM")

    xlm_sac = Asset.native().contract_id(PASSPHRASE)
    print(f"native XLM SAC={xlm_sac}")

    if not os.path.exists(WASM_PATH):
        raise SystemExit(
            f"wasm not found at {WASM_PATH}; build it first with "
            "`stellar contract build`"
        )
    with open(WASM_PATH, "rb") as f:
        wasm = f.read()
    wasm_hash = hashlib.sha256(wasm).digest()
    submit("upload_wasm", funder, lambda tx: tx.append_upload_contract_wasm_op(wasm))
    from stellar_sdk import Address

    contract_id = submit(
        "deploy",
        funder,
        lambda tx: tx.append_create_contract_op(
            wasm_hash, Address(funder.public_key), salt=os.urandom(32)
        ),
    )
    contract_id = contract_id.address  # Address object -> strkey string
    results["deploy"]["result"] = contract_id
    print(f"contract={contract_id}")

    now = ledger_now()
    inner_a0 = sha("ledgerlatch demo milestone 0: draft deliverable v1")
    inner_a1 = sha("ledgerlatch demo milestone 1: final deliverable v1")
    inner_b = sha("ledgerlatch demo deliverable that never arrives")
    inner_c = sha("ledgerlatch demo disputed deliverable")
    checkpoint = sha("ledgerlatch demo checkpoint: draft ready")
    evidence = sha("ledgerlatch demo dispute evidence: partial delivery")
    ruling = sha("ledgerlatch demo ruling: 70 percent delivered")

    # Latch A: two milestones, settled independently (partial release).
    latch_a = invoke(
        "create_a", funder, contract_id, "create_milestone_latch",
        [scval.to_address(funder.public_key), scval.to_address(worker.public_key),
         scval.to_address(xlm_sac),
         scval.to_vec([
             milestone_spec(60_000_000, commitment(inner_a0), now + 3600),
             milestone_spec(40_000_000, commitment(inner_a1), now + 7200),
         ]),
         scval.to_void()],  # arbiter: None
    )
    # Latch B: single milestone, short deadline, will expire unproven.
    deadline_b = ledger_now() + 90  # right before create_b, not stale
    latch_b = invoke(
        "create_b", funder, contract_id, "create_latch",
        [scval.to_address(funder.public_key), scval.to_address(worker.public_key),
         scval.to_address(xlm_sac), scval.to_int128(50_000_000),
         scval.to_bytes(commitment(inner_b)), scval.to_uint64(deadline_b),
         scval.to_void()],
    )
    # Latch C: single milestone with an arbiter, will be disputed + split.
    latch_c = invoke(
        "create_c", funder, contract_id, "create_latch",
        [scval.to_address(funder.public_key), scval.to_address(worker.public_key),
         scval.to_address(xlm_sac), scval.to_int128(30_000_000),
         scval.to_bytes(commitment(inner_c)), scval.to_uint64(ledger_now() + 3600),
         scval.to_address(arbiter.public_key)],  # arbiter: Some(...)
    )

    invoke("checkpoint_a", worker, contract_id, "submit_checkpoint",
           [scval.to_address(worker.public_key), scval.to_uint64(latch_a),
            scval.to_bytes(checkpoint)])
    invoke("proof_a0", worker, contract_id, "submit_proof",
           [scval.to_address(worker.public_key), scval.to_uint64(latch_a),
            scval.to_uint32(0), scval.to_bytes(inner_a0)])
    invoke("release_a_partial", funder, contract_id, "release",
           [scval.to_uint64(latch_a)])
    print(f"worker balance after partial release: "
          f"{native_balance(worker.public_key)} XLM")
    invoke("proof_a1", worker, contract_id, "submit_proof",
           [scval.to_address(worker.public_key), scval.to_uint64(latch_a),
            scval.to_uint32(1), scval.to_bytes(inner_a1)])
    invoke("release_a_final", funder, contract_id, "release",
           [scval.to_uint64(latch_a)])

    invoke("dispute_c", funder, contract_id, "raise_dispute",
           [scval.to_address(funder.public_key), scval.to_uint64(latch_c),
            scval.to_uint32(0), scval.to_bytes(evidence)])
    invoke("resolve_c", arbiter, contract_id, "resolve_dispute",
           [scval.to_address(arbiter.public_key), scval.to_uint64(latch_c),
            scval.to_uint32(0), scval.to_uint32(7000), scval.to_bytes(ruling)])
    print(f"worker balance after dispute split: "
          f"{native_balance(worker.public_key)} XLM")

    # Wait on ledger time, not the local clock: refund opens only when the
    # ledger timestamp is strictly past the deadline.
    waited = 0
    while ledger_now() <= deadline_b:
        if waited == 0:
            print("waiting for latch B deadline to pass on-ledger…")
        if waited > 180:
            raise RuntimeError("timed out waiting for latch B deadline")
        time.sleep(5)
        waited += 5
    invoke("refund_b", funder, contract_id, "refund", [scval.to_uint64(latch_b)])
    print(f"funder balance after refund: {native_balance(funder.public_key)} XLM")

    # Read-only verification of final state via simulation.
    def view(fn, params):
        account = server.load_account(funder.public_key)
        tx = (
            TransactionBuilder(account, PASSPHRASE, base_fee=100)
            .append_invoke_contract_function_op(contract_id, fn, params)
            .set_timeout(30)
            .build()
        )
        sim = preflight(tx)
        return scval.to_native(xdr.SCVal.from_xdr(sim.results[0].xdr))

    state = {
        "latch_a": to_jsonable(view("get_latch", [scval.to_uint64(latch_a)])),
        "latch_b": to_jsonable(view("get_latch", [scval.to_uint64(latch_b)])),
        "latch_c": to_jsonable(view("get_latch", [scval.to_uint64(latch_c)])),
        "receipt_count": view("receipt_count", []),
        "head_hash": view("head_hash", []).hex(),
    }
    receipts = [to_jsonable(view("get_receipt", [scval.to_uint64(i)]))
                for i in range(state["receipt_count"])]
    if len(receipts) != 5:
        raise RuntimeError("unexpected receipt count")
    for i, inner in enumerate((inner_a0, inner_a1)):
        stored = state["latch_a"]["milestones"][i]["proof_commitment"]
        if receipts[i + 1]["hash"] != inner.hex() or commitment(inner).hex() != stored:
            raise RuntimeError(f"incorrect proof receipt for milestone {i}")
    state["receipts"] = receipts
    print("final state:", json.dumps(state, indent=2))

    out = {
        "network": "stellar-testnet",
        "contract_id": contract_id,
        "funder": funder.public_key,
        "worker": worker.public_key,
        "arbiter": arbiter.public_key,
        "xlm_sac": xlm_sac,
        "transactions": results,
        "final_state": state,
    }
    print("Verified receipt head", verify(out))
    with open(args.out, "w") as f:
        json.dump(out, f, indent=2)
    print(f"wrote {args.out}")


if __name__ == "__main__":
    main()
