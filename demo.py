#!/usr/bin/env python3
"""LedgerLatch end-to-end demo on Stellar TESTNET (no real funds).

Flow: friendbot-fund a funder and a worker -> upload + deploy the contract ->
latch A: create (10 XLM) -> checkpoint -> proof -> release to worker;
latch B: create (5 XLM, 75s deadline) -> expires unproven -> refund to funder.
Prints every transaction hash and writes demo-output.json.

Requires: pip install stellar-sdk, and the wasm built with
`stellar contract build` (target/wasm32v1-none/release/ledgerlatch.wasm).
"""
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
        data = json.load(open(KEYS_PATH))
        return Keypair.from_secret(data["funder"]), Keypair.from_secret(data["worker"])
    funder, worker = Keypair.random(), Keypair.random()
    json.dump(
        {"funder": funder.secret, "worker": worker.secret}, open(KEYS_PATH, "w")
    )
    return funder, worker


def friendbot_fund(public_key: str):
    r = requests.get(
        "https://friendbot.stellar.org", params={"addr": public_key}, timeout=60
    )
    print(f"  friendbot {public_key[:8]}… -> HTTP {r.status_code}")


def native_balance(public_key: str) -> str:
    r = requests.get(
        f"https://horizon-testnet.stellar.org/accounts/{public_key}", timeout=60
    )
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


def main():
    funder, worker = load_or_create_keys()
    print(f"funder={funder.public_key}\nworker={worker.public_key}")
    for kp in (funder, worker):
        try:
            server.load_account(kp.public_key)
        except Exception:
            friendbot_fund(kp.public_key)
    print(f"balances: funder={native_balance(funder.public_key)} XLM, "
          f"worker={native_balance(worker.public_key)} XLM")

    xlm_sac = Asset.native().contract_id(PASSPHRASE)
    print(f"native XLM SAC={xlm_sac}")

    wasm = open(WASM_PATH, "rb").read()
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

    now = int(time.time())
    commit_a = sha("ledgerlatch demo deliverable v1")
    commit_b = sha("ledgerlatch demo deliverable that never arrives")
    checkpoint = sha("ledgerlatch demo checkpoint: draft ready")

    latch_a = invoke(
        "create_a", funder, contract_id, "create_latch",
        [scval.to_address(funder.public_key), scval.to_address(worker.public_key),
         scval.to_address(xlm_sac), scval.to_int128(100_000_000),
         scval.to_bytes(commit_a), scval.to_uint64(now + 3600)],
    )
    deadline_b = now + 75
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

    wait = deadline_b + 8 - int(time.time())
    if wait > 0:
        print(f"waiting {wait}s for latch B deadline to pass…")
        time.sleep(wait)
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
        return scval.to_native(xdr.SCVal.from_xdr(sim.results[0].xdr))

    state = {
        "latch_a": str(view("get_latch", [scval.to_uint64(latch_a)])),
        "latch_b": str(view("get_latch", [scval.to_uint64(latch_b)])),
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
    json.dump(out, open(OUT_PATH, "w"), indent=2)
    print(f"wrote {OUT_PATH}")


if __name__ == "__main__":
    main()
