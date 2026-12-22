# LedgerLatch

Milestone escrow for agent/human freelance work on Stellar, where payment
release is tied to a **proof-hash receipt chain**. Built for Stellar Hacks:
Full Orbit (testnet; no real funds).

## Problem

Freelance/agent work paid in crypto usually means one side trusts the other:
the worker delivers and hopes to be paid, or the funder pays upfront and
hopes for delivery. Plain escrow helps, but release still depends on a
custodian or on the funder clicking "approve" — and the history of what was
delivered, and when, lives in chat logs that either side can edit.

## How LedgerLatch works

1. **Create a latch.** The funder locks a token amount in the Soroban
   contract, naming the worker, the SHA-256 hash of the agreed deliverable
   (the *proof commitment*), and a deadline.
2. **Work in the open.** The worker records progress checkpoint hashes.
   Every receipt — checkpoint or final proof — is appended to a single
   global, append-only chain:
   `receipt_hash = SHA-256(prev_hash ‖ latch_id ‖ kind ‖ hash ‖ timestamp)`.
   Rewriting or reordering history breaks every later link.
3. **Prove.** The worker submits the deliverable hash. If it doesn't match
   the commitment, the contract rejects it and records nothing. If it
   matches, the proof is chained and the latch becomes `Proven`.
4. **Release.** Anyone can trigger payout to the worker once proven — the
   proof check is objective, so the funder cannot hold earned payment
   hostage by refusing to approve.
5. **Refund.** If the deadline passes with no matching proof, anyone can
   trigger a refund to the funder. A proven latch can never be refunded;
   released/refunded latches are final (no double payout).

Anyone can audit the whole history with the static verifier page
(`ui/index.html`), which reads contract state via Soroban RPC simulation
(read-only, no wallet) and recomputes every link of the chain in the
browser.

## Architecture

- `src/lib.rs` — the Soroban contract (Rust, `soroban-sdk` 30, protocol 30).
  One contract holds many latches; escrow uses the token's Stellar Asset
  Contract (the demo uses native XLM on testnet, any SAC token works).
  Latches/receipts live in persistent storage with TTL extension; counters
  and the chain head live in instance storage. Events: `created`,
  `proven`, `released`, `refunded`.
- `src/test.rs` — unit tests: create/lock, prove→release, wrong-hash
  rejection, double-release rejection, refund after deadline, proven latch
  cannot be refunded, receipt-chain linkage + independent hash
  recomputation, checkpoint doesn't unlock, only the named worker can
  submit, invalid params, unknown latch.
- `demo.py` — scripted end-to-end run on testnet (Python `stellar-sdk`):
  friendbot-funded funder and worker, deploy, latch A (checkpoint → proof
  → release), latch B (expires unproven → refund). Writes
  `demo-output.json` with tx hashes.
- `ui/index.html` — single-file verifier UI (Stellar JS SDK via CDN,
  Soroban RPC `simulateTransaction` reads, in-browser SHA-256 chain check).

### Contract interface

| Function | Caller | Effect |
|---|---|---|
| `create_latch(funder, worker, token, amount, proof_commitment, deadline) -> u64` | funder (auth) | locks funds, returns latch id |
| `submit_checkpoint(worker, latch_id, checkpoint_hash) -> BytesN<32>` | worker (auth) | appends checkpoint receipt, returns chain head |
| `submit_proof(worker, latch_id, proof_hash) -> BytesN<32>` | worker (auth) | rejects wrong hash; on match chains proof, latch → `Proven` |
| `release(latch_id)` | anyone | `Proven` latch pays worker |
| `refund(latch_id)` | anyone | expired unproven latch refunds funder |
| `get_latch(id)`, `latch_count()`, `get_receipt(i)`, `receipt_count()`, `head_hash()` | views | verifier reads |

## Run it

Prerequisites: Rust ≥ 1.91 with the `wasm32v1-none` target and Stellar CLI
≥ 30 (`stellar contract build` is required with `soroban-sdk` 30).

```bash
rustup target add wasm32v1-none
cargo test                 # unit tests
stellar contract build     # -> target/wasm32v1-none/release/ledgerlatch.wasm
pip install stellar-sdk && python3 demo.py   # full testnet lifecycle
# verifier: serve ui/ statically (or open the file) and click verify
python3 -m http.server -d ui 8080
```

## Testnet deployment (demo run)

Contract: [`CDW235MLKH7KXGGIFSWD2Q2OLZWEP3NM56NVX2NTMUVH65Z4RSE2YHP2`](https://stellar.expert/explorer/testnet/contract/CDW235MLKH7KXGGIFSWD2Q2OLZWEP3NM56NVX2NTMUVH65Z4RSE2YHP2)
Funder: `GDO2Y7KEWKBH5HX7UMO72JMS45GWSX45AGWS2ODAH2T4HSSMHHIUMCGZ` · Worker: `GCTBIECS4GAR2AZ6TUEWW6AVQTJUU42UFQZFYLWQIMMKNXLBBZ3RX676` · Token: native XLM SAC `CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC`

Demo run: latch 0 (10 XLM) checkpoint → proof → **Released** to worker;
latch 1 (5 XLM) expired unproven → **Refunded** to funder.
Receipt chain head: `47ea6448a62ae32a29b84abdad490c88bdeefc9c2eba60cfbf5189fea6aafdbd`

| Step | Transaction |
|---|---|
| upload_wasm | [`ed45c2262f0980b0…`](https://stellar.expert/explorer/testnet/tx/ed45c2262f0980b06383cc46ac9b5f514063d0375a0c6dce65cf12e99839d56a) |
| deploy | [`e03620f7bbdf3268…`](https://stellar.expert/explorer/testnet/tx/e03620f7bbdf32683c5713c4e48b06edb7317ba94eca58017c98f54aec671098) |
| create_a | [`58485b4ba77b2aba…`](https://stellar.expert/explorer/testnet/tx/58485b4ba77b2abac908f6b6d3489fd898c948294c56eb1b5bbad06882a3f7f6) |
| create_b | [`0d70a874eb411b57…`](https://stellar.expert/explorer/testnet/tx/0d70a874eb411b570cfbca14b9271b8bdc21c8f72839cbfb8fe7968900f5be9a) |
| checkpoint_a | [`a5507d72103bb0e5…`](https://stellar.expert/explorer/testnet/tx/a5507d72103bb0e579b0ff66cd2bf04b995e2ba6edbdea3437429b306ff593ee) |
| proof_a | [`8d52a79963910d66…`](https://stellar.expert/explorer/testnet/tx/8d52a79963910d6637bd823d3201b42563fd74d66d77c751124d2b7eca9bda3a) |
| release_a | [`33e58ec87625843d…`](https://stellar.expert/explorer/testnet/tx/33e58ec87625843d0669fe37319acf7660ed0b1fc8b67b012e0b2a2029b5c545) |
| refund_b | [`3cf574d7f56fff01…`](https://stellar.expert/explorer/testnet/tx/3cf574d7f56fff0176b494a66d073fe5e396912b85393d55a8db61bff95a3c9e) |

Explorer: https://stellar.expert/explorer/testnet/contract/CDW235MLKH7KXGGIFSWD2Q2OLZWEP3NM56NVX2NTMUVH65Z4RSE2YHP2

## Design notes / honest limits

- The commitment is a hash of the deliverable agreed up front. LedgerLatch
  proves *the agreed artifact was delivered by the deadline*; judging
  subjective quality still needs the parties to agree on what hash counts
  (e.g. hash of a spec-conforming file, a signed release, a test report).
- Permissionless `release`/`refund` is deliberate: outcomes are fully
  determined by on-chain state, so neither side can block the other.
- The latch token must be a standard Stellar Asset Contract (or a
  SEP-41 token with honest transfer semantics); the contract trusts the
  token's `transfer` to move the stated amount.
- Storage TTLs are extended (~30 days) on every write, including the
  instance storage holding the counters/chain head, so ids cannot be
  reused while latches are active. A latch left untouched far beyond its
  deadline would eventually need its TTL bumped by anyone before release.
- Testnet only in this submission; no mainnet funds. A mainnet version
  would want an audit, multi-milestone latches, and dispute hooks.
