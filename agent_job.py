"""Scripted payer and worker, one real Stellar testnet job, no LLM or live funds."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import secrets

from stellar_sdk import Asset, TransactionBuilder, scval, xdr
from stellar_sdk.exceptions import AccountNotFoundException

import demo

ROOT = Path(__file__).resolve().parent
AMOUNT = 200_000_000  # 20 test XLM
BASE = "https://miretti67.github.io/ledgerlatch/ui/"


def check(condition, message):
    if not condition:
        raise RuntimeError(message)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, default=Path("agent-run.local"))
    args = parser.parse_args()
    # Reserve a new folder first. A repeat command never resubmits this job.
    args.out.mkdir(exist_ok=False)
    deployment = json.loads((ROOT / "demo-output.json").read_text())
    cid = deployment["contract_id"]
    check(demo.server.get_network().passphrase == demo.PASSPHRASE, "Expected Stellar testnet")
    payer, worker, _ = demo.load_or_create_keys()
    for agent in (payer, worker):
        try:
            demo.server.load_account(agent.public_key)
        except AccountNotFoundException:
            demo.friendbot_fund(agent.public_key)

    def view(method, *params):
        source = demo.server.load_account(payer.public_key)
        tx = (TransactionBuilder(source, demo.PASSPHRASE, base_fee=100)
              .append_invoke_contract_function_op(cid, method, list(params))
              .set_timeout(60).build())
        result = demo.preflight(tx)
        return demo.to_jsonable(scval.to_native(xdr.SCVal.from_xdr(result.results[0].xdr)))

    # A new version per job keeps this public fixture from reusing a prior reveal.
    version = secrets.token_hex(8)
    export = f"version,units\n{version},12\n".encode()
    terms = f"Deliver sample export {version} as UTF-8 CSV for 20 test XLM.".encode()
    (args.out / "terms.txt").write_bytes(terms)
    h = sha256(export).digest()
    commitment = demo.commitment(h)
    token = Asset.native().contract_id(demo.PASSPHRASE)
    deadline = demo.server.get_latest_ledger().close_time + 3600
    first = view("receipt_count")
    print("Stellar testnet", cid, "version", version)
    # Payer agent funds exactly one milestone. Only C and the terms digest are public.
    job = demo.invoke("lock", payer, cid, "create_with_terms", [
        scval.to_address(payer.public_key), scval.to_address(worker.public_key),
        scval.to_address(token), scval.to_vec([demo.milestone_spec(AMOUNT, commitment, deadline)]),
        scval.to_void(), scval.to_bytes(sha256(terms).digest())])
    jid = scval.to_uint64(job)
    latch = view("get_latch", jid)
    m = latch["milestones"][0]
    check(latch["worker"] == worker.public_key and latch["funder"] == payer.public_key
          and latch["token"] == token and latch["terms_hash"] == sha256(terms).hexdigest()
          and m["amount"] == AMOUNT and m["proof_commitment"] == commitment.hex()
          and m["status"] == "Open" and m["deadline"] == deadline, "Unexpected job terms")
    # Worker agent reveals h. Locate its receipt even if other jobs append concurrently.
    head = demo.invoke("reveal", worker, cid, "submit_proof", [
        scval.to_address(worker.public_key), jid, scval.to_uint32(0), scval.to_bytes(h)])
    for i in range(first, view("receipt_count")):
        receipt = view("get_receipt", scval.to_uint64(i))
        if receipt["receipt_hash"] == head.hex():
            break
    else:
        raise RuntimeError("Proof receipt missing")
    check(receipt["kind"] == "Proof" and receipt["latch_id"] == job
          and receipt["milestone_index"] == 0 and receipt["hash"] == h.hex(), "Wrong receipt")
    # Separate handoff via a local file. Payment eligibility already exists.
    delivered = args.out / "export.csv"
    delivered.write_bytes(export)
    check(sha256(delivered.read_bytes()).hexdigest() == receipt["hash"], "File mismatch")
    paid = demo.invoke("release", worker, cid, "release", [jid])
    final = view("get_latch", jid)
    check(paid == AMOUNT and final["milestones"][0]["status"] == "Released", "Unconfirmed payout")
    out = dict(network="stellar-testnet", contract_id=cid, latch_id=job, latch=final,
               receipt=receipt, proof_link=f"{BASE}?receipt={i}", transactions=demo.results)
    (args.out / "agent-output.json").write_text(json.dumps(out, indent=2) + "\n")
    print("PASS · 20 test XLM released ·", out["proof_link"])


if __name__ == "__main__":
    main()
