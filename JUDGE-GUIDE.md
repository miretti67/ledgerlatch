# Verify a LedgerLatch payment in two minutes

**One payer, one worker, one CSV export.** The payer locked 20 test XLM.
The worker revealed a matching digest and triggered payment. Both accounts
ran through the Stellar SDK in [one script](agent_job.py).

## Check the evidence

1. Run `python3 -m http.server 8080 --bind 127.0.0.1` in this checkout.
   Open [proof #5](http://localhost:8080/ui/?receipt=5). The verifier reads
   Stellar testnet without a wallet. The app and overview are at
   [/app/](http://localhost:8080/app/) and [/](http://localhost:8080/).
2. Look for **PASS**, **20 XLM · Released**, latch D, milestone 0.
   The verifier checks SHA-256 of the 32 raw reveal bytes against the public
   commitment and recomputes the linked receipts. Copying the commitment
   itself fails. The chain records proofs separately from transfers.
3. Compare the [lock](https://stellar.expert/explorer/testnet/tx/0b7da9321fd6893218d53c6329d61ffc2ba07ecc05f1c2d0de5b696521e28f28), [reveal](https://stellar.expert/explorer/testnet/tx/c03fa2184c76132026a420d9396ce201a169943d56886a8c65deebd3c28ec5b7) and [release](https://stellar.expert/explorer/testnet/tx/25f97efcc2be82f4acab3e346c938f31cd83fdcdb4379ad388730975b277751f)
   on Stellar Expert. Select **Check my file** and use
   [the original CSV](examples/agent/export.csv). Comparison runs locally.
   Changing even a newline changes the digest.
4. Check [the recorded latch](examples/agent/agent-output.json). Its terms
   hash binds [these bytes](examples/agent/terms.txt). It cannot establish
   that the worker agreed.

## Testnet record

[Deployment](https://stellar.expert/explorer/testnet/tx/70d2274ada66d9242d8328892e9884cc6d28b06bc7ca27f31c206e44b7dff29d) returned
[`CDLFVIZ2VNPSH4RTAEFPITA3XJWSPPEGEJVSZ2MFEZBUWLMN6YUIFBBC`](https://stellar.expert/explorer/testnet/contract/CDLFVIZ2VNPSH4RTAEFPITA3XJWSPPEGEJVSZ2MFEZBUWLMN6YUIFBBC)
in ledger 6,384,559. The on-chain WASM hash matched the local build,
`fe66e06b0d24fe763654a775b7ed857737e7bc69c034f53cda1fea55b71c86c3`.

| Latch | Test XLM | State |
|---|---:|---|
| A | 6 + 4 | Released in two calls |
| B | 5 | Expired and refunded |
| C | 3 | Referee paid 2.1 to worker and 0.9 to payer |
| D | 20 | One proof and one release |

[The first run](demo-output.json) recorded five receipts. Job D brought
the count to six and the head to `40eac454ff1654164e3aad5bc0338cff5a73d638409c8e943474f407cffc889b`.
Later jobs can extend the chain. RPC reads require a reachable testnet
and live ledger entries. For an offline check, run `python3 verify_demo.py`.

## Check the rules

Run `cargo test --locked` for the 49 Rust tests. These include rejected
copies of the public commitment, wrong reveals, successful matches, refunds,
arbitration and the timeout boundary. The tests advance ledger time. The
recorded referee ruled before the cutoff. After seven days anyone can submit
the fallback transaction and split disputed funds equally, rounding any
odd stroop to the payer.

An agent with an exact export can compute the commitment (Mode A). A client
who sees only a freelancer’s preview must trust its relationship to the
commitment (Mode B). Approval-based escrow such as Trustless Work supports
human evaluation. Here a matching reveal immediately ends dispute eligibility.
It proves digest knowledge only. Send files separately and judge quality
before funding. Testnet only. Fees can exceed the payout.
