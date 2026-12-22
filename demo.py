#!/usr/bin/env python3
"""LedgerLatch end-to-end demo on Stellar TESTNET (no real funds).

Flow: friendbot-fund a funder and a worker -> upload + deploy the contract ->
latch A: create (10 XLM) -> checkpoint -> proof -> release to worker;
latch B: create (5 XLM, 75s deadline) -> expires unproven -> refund to funder.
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


def load_or_create_keys():
    if os.path.exists(KEYS_PATH):
        # Testnet secrets, but keep them owner-only regardless of umask.
        os.chmod(KEYS_PATH, 0o600)
        try:
            with open(KEYS_PATH) as f:
                data = json.load(f)
            return Keypair.from_secret(data["funder"]), Keypair.from_secret(
                data["worker"]
            )
        except (ValueError, KeyError) as e:
            raise RuntimeError(
                f"{KEYS_PATH} exists but is not valid demo keys JSON "
                f"({type(e).__name__}); fix or delete it and rerun"
            ) from None
    funder, worker = Keypair.random(), Keypair.random()
    fd = os.open(KEYS_PATH, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
    with os.fdopen(fd, "w") as f:
        json.dump({"funder": funder.secret, "worker": worker.secret}, f)
    return funder, worker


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


def submit(label: str, source: Keypair, build_op) -> object:
    """Build, simulate/prepare, sign, send, poll; return native return value."""
    account = server.load_account(source.public_key)
    tx = (
        TransactionBuilder(account, PASSPHRASE, base_fee=100)
        .set_timeout(120)
    )
    build_op(tx)
    tx = tx.build()
    tx = server.prepare_transaction(tx)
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


def latch_to_json(latch) -> dict:
    """Convert a scval.to_native latch dict to plain JSON-native values."""
    if not isinstance(latch, dict):
        return {"raw": str(latch)}
    out = {}
    for k, v in latch.items():
        if isinstance(v, bytes):
            out[k] = v.hex()
        elif isinstance(v, list):  # enum, e.g. status == ["Released"]
            out[k] = v[0] if v else None
        elif hasattr(v, "address"):  # stellar_sdk Address
            out[k] = v.address
        else:
            out[k] = v
    return out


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

    funder, worker = load_or_create_keys()
    print(f"funder={funder.public_key}\nworker={worker.public_key}")
    for kp in (funder, worker):
        try:
            server.load_account(kp.public_key)
        except AccountNotFoundException:
            friendbot_fund(kp.public_key)
    print(f"balances: funder={native_balance(funder.public_key)} XLM, "
          f"worker={native_balance(worker.public_key)} XLM")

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
    commit_a = sha("ledgerlatch demo deliverable v1")
    commit_b = sha("ledgerlatch demo deliverable that never arrives")
    checkpoint = sha("ledgerlatch demo checkpoint: draft ready")

    latch_a = invoke(
        "create_a", funder, contract_id, "create_latch",
        [scval.to_address(funder.public_key), scval.to_address(worker.public_key),
         scval.to_address(xlm_sac), scval.to_int128(100_000_000),
         scval.to_bytes(commit_a), scval.to_uint64(now + 3600)],
    )
    deadline_b = ledger_now() + 75  # right before create_b, not stale
    latch_b = invoke(
        "create_b", funder, contract_id, "create_latch",
        [scval.to_address(funder.public_key), scval.to_address(worker.public_key),
         scval.to_address(xlm_sac), scval.to_int128(50_000_000),
         scval.to_bytes(commit_b), scval.to_uint64(deadline_b)],
    )

    invoke("checkpoint_a", worker, contract_id, "submit_checkpoint",
           [scval.to_address(worker.public_key), scval.to_uint64(latch_a),
            scval.to_bytes(checkpoint)])
    invoke("proof_a", worker, contract_id, "submit_proof",
           [scval.to_address(worker.public_key), scval.to_uint64(latch_a),
            scval.to_bytes(commit_a)])
    invoke("release_a", funder, contract_id, "release", [scval.to_uint64(latch_a)])
    print(f"worker balance after release: {native_balance(worker.public_key)} XLM")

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
        sim = server.simulate_transaction(tx)
        if sim.error:
            raise RuntimeError(f"view {fn} simulation failed: {sim.error}")
        return scval.to_native(xdr.SCVal.from_xdr(sim.results[0].xdr))

    state = {
        "latch_a": latch_to_json(view("get_latch", [scval.to_uint64(latch_a)])),
        "latch_b": latch_to_json(view("get_latch", [scval.to_uint64(latch_b)])),
        "receipt_count": view("receipt_count", []),
        "head_hash": view("head_hash", []).hex(),
    }
    print("final state:", json.dumps(state, indent=2))

    out = {
        "network": "stellar-testnet",
        "contract_id": contract_id,
        "funder": funder.public_key,
        "worker": worker.public_key,
        "xlm_sac": xlm_sac,
        "transactions": results,
        "final_state": state,
    }
    with open(args.out, "w") as f:
        json.dump(out, f, indent=2)
    print(f"wrote {args.out}")


if __name__ == "__main__":
    main()
