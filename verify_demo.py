"""Check the recorded LedgerLatch demo offline. Live verification lives in ui/."""
from hashlib import sha256
import json
from pathlib import Path
import struct
import sys


def require(condition, message):
    if not condition:
        raise ValueError(message)


def verify(run):
    state = run["final_state"]
    latches = [state["latch_" + k] for k in "abc"]
    require(run["network"] == "stellar-testnet", "wrong network")
    require(run["transactions"]["deploy"]["result"] == run["contract_id"], "wrong ID")
    expected = [[(60000000, "Released"), (40000000, "Released")],
                [(50000000, "Refunded")], [(30000000, "Resolved")]]
    for latch, amounts in zip(latches, expected):
        require(latch["token"] == run["xlm_sac"], "wrong asset")
        require([(m["amount"], m["status"]) for m in latch["milestones"]] == amounts,
                "incorrect settlement")
    for name, result in [("release_a_partial", "60000000"), ("release_a_final", "40000000"),
                         ("refund_b", "50000000"), ("resolve_c", "[21000000, 9000000]")]:
        require(run["transactions"][name]["result"] == result, name)
    receipts = state["receipts"]
    require(len(receipts) == state["receipt_count"] == 5, "wrong receipt count")
    previous = bytes(32)
    kinds = ["Checkpoint", "Proof", "Dispute", "Resolution"]
    expected_links = [(0, 0, None, None), (0, 1, 0, None), (0, 1, 1, None),
                      (2, 2, 0, None), (2, 3, 0, 7000)]
    for i, r in enumerate(receipts):
        require(r["index"] == i and r["prev_hash"] == previous.hex(), f"broken link {i}")
        kind = kinds.index(r["kind"])
        latch, ms, bps = r["latch_id"], r["milestone_index"], r["worker_bps"]
        require((latch, kind, ms, bps) == expected_links[i], f"unexpected receipt {i}")
        digest = bytes.fromhex(r["hash"])
        require(len(digest) == 32, "bad digest length")
        if kind == 1:
            milestone = latches[latch]["milestones"][ms]
            require(sha256(digest).hexdigest() == milestone["proof_commitment"],
                    f"invalid reveal {i}")
        encoded = struct.pack(">QBII32sQ", latch, kind, 0xffffffff if ms is None else ms,
                              0xffffffff if bps is None else bps, digest, r["timestamp"])
        previous = sha256(previous + encoded).digest()
        require(previous.hex() == r["receipt_hash"], f"bad receipt {i}")
    require(previous.hex() == state["head_hash"], "incorrect head")
    return previous.hex()


if __name__ == "__main__":
    path = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).with_name("demo-output.json")
    print("PASS · recorded run · 5 receipts ·", verify(json.loads(path.read_text())))
