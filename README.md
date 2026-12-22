![LedgerLatch — One job. One proof. One release.](docs/banner.png)

# LedgerLatch

[![CI](https://github.com/miretti67/ledgerlatch/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/miretti67/ledgerlatch/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

**Milestone escrow for agent jobs on Stellar testnet.** One payer, one worker, one job, one milestone, one proof link, one release.

Stellar holds the payment under rules both parties can check. The worker
reveals the agreed file digest. A match lets anyone trigger payment to the
named worker. No approve button.

[Judge guide](JUDGE-GUIDE.md) · [Recorded agent job](examples/agent/agent-output.json) · [Testnet payout](https://stellar.expert/explorer/testnet/tx/25f97efcc2be82f4acab3e346c938f31cd83fdcdb4379ad388730975b277751f) · [Run the site locally](#host-the-verifier-github-pages-zero-build)

**Try one real job.** Serve this checkout on localhost and open
[/ui/?receipt=5](http://localhost:8080/ui/?receipt=5). A payer script
[locked 20 test XLM](https://stellar.expert/explorer/testnet/tx/0b7da9321fd6893218d53c6329d61ffc2ba07ecc05f1c2d0de5b696521e28f28) for one CSV export. The worker
[revealed its digest](https://stellar.expert/explorer/testnet/tx/c03fa2184c76132026a420d9396ce201a169943d56886a8c65deebd3c28ec5b7) and called
[release](https://stellar.expert/explorer/testnet/tx/25f97efcc2be82f4acab3e346c938f31cd83fdcdb4379ad388730975b277751f). Compare the [exact CSV](examples/agent/export.csv)
with the proof using **Check my file**. The transaction confirms payment.

- **Mode A · Exact file.** A payer agent knows the expected bytes of a specific
  export and can compute the commitment independently.
- **Mode B · Preview first.** A client reviews a freelancer’s design preview
  and locks a small installment against the worker’s public commitment.
  The client trusts that it describes the file they saw.

The app shows the XLM amount with approximate USD and local values. Naira
is the default. CoinGecko receives a fixed currency list. The rate has a
timestamp and the page labels saved quotes. Only XLM enters the transaction.
Test XLM has no cash value.

**What still needs trust.** A worker can know the digest without holding or
sending the file. Send files separately. A successful reveal closes disputes
immediately. It cannot judge the work, establish authorship or verify that a
preview represents the file. Keep each commitment unique. Use test XLM only.

## Recorded settlement paths

The recorded testnet jobs cover these paths:
**A** two milestones (6 + 4 XLM) — checkpoint → prove milestone 0 →
partial release → prove milestone 1 → release the rest;
**B** one milestone (5 XLM) expires unproven → refunded;
**C** one milestone (3 XLM) with an arbiter — disputed → resolved 70/30.
**D** one 20 XLM export with terms → proof #5 → release.

## Why agents?

In an approval-based workflow such as [Trustless Work](https://docs.trustlesswork.com/trustless-work/introduction/technology-overview/roles-in-trustless-work), a reviewer can evaluate a milestone after submission. That makes
sense for subjective work. For a fixed artifact with an agreed digest, a
reviewer can become an unnecessary dependency. LedgerLatch makes that
particular release condition machine-checkable and gives both sides the same
public proof link. This is useful only when the parties accept separate file
handoff and have a way to agree on the artifact in advance.

## How LedgerLatch works

1. **Create a latch.** The funder locks a token amount in the Soroban
   contract as 1–10 milestones, each with its own amount, hash of the agreed
   file’s hash (the *proof commitment*), and deadline — plus an
   optional arbiter both parties agree on up front. Funding is verified by
   balance delta: if the contract's balance doesn't increase by exactly the
   latch total (fee-on-transfer token), creation reverts.
2. **Work in the open.** The worker records progress checkpoint hashes
   (capped at 64 per latch). Every receipt — checkpoint, proof, dispute,
   resolution or timeout — is appended to a single global, append-only chain:
   `receipt_hash = SHA-256(prev_hash ‖ latch_id ‖ kind ‖ milestone ‖ worker_bps ‖ hash ‖ timestamp)`.
   Rewriting or reordering history, including a dispute split, breaks every
   later link.
3. **Prove.** The worker reveals the file digest `h`. If `SHA-256(h)`
   differs from that milestone's commitment, the contract rejects it and
   records nothing. If it matches, the proof is chained and the milestone
   becomes `Proven`.
4. **Release.** Anyone can trigger payout of all proven milestones — the
   proof check is objective, so the funder cannot hold earned payment
   hostage by refusing to approve. Milestones settle independently:
   partial release is the normal path.
5. **Refund.** Milestones that pass their deadline unproven refund to the
   funder, again triggered by anyone. A proven milestone can never be
   refunded; settled milestones are final (no double payout).
6. **Dispute (optional arbiter).** Either party can dispute an *open*
   milestone up to its deadline, freezing it; the arbiter then splits it by
   basis points (e.g. 7000 = 70% worker / 30% funder), with the split bound
   into the receipt chain. Only open milestones can enter dispute.
   The referee has seven days from the dispute. At the cutoff the ruling
   window closes and anyone can call `timeout_dispute` for a fixed 50/50
   split. The payer gets any odd stroop. Someone must send a transaction.
   A timeout receipt records the fallback. Tests move the ledger clock to
   check the cutoff. The live demo used a timely ruling.

**Optional terms.** The payer can pin SHA-256 of the exact terms bytes using
`create_with_terms`. The digest is public on the latch. It records the payer’s
choice and cannot establish worker consent. Keep the actual terms separately.

Anyone can audit the linked proof and dispute history with the static verifier page
(`ui/index.html`), which reads contract state via Soroban RPC simulation
(read-only, no wallet) and recomputes every link of the chain in the
browser.

## What the reveal establishes

1. **Preview.** The worker picks the exact file at `/ui/#file-check`. Compute
   `h = SHA-256(file bytes)` locally, then `C = SHA-256(h)` over the **32 raw bytes**
   of h. Only share the public C and a preview. Keep h private until reveal.
2. **Lock a portion.** The buyer enters C at `/app/`. Direct contract clients
   must pass C in `proof_commitment`. A contract cannot tell how a caller
   derived arbitrary bytes. Never send h at creation or reuse it for a
   checkpoint, evidence, or another milestone. Use a distinct file per milestone.
3. **Reveal and send.** The authorized worker submits h before or at the
   deadline and sends the file separately. The contract checks SHA-256(h) against
   C. The proof receipt stores h. A successful reveal closes disputes and
   makes payment releasable immediately. Someone still has to call `release`.
4. **Verify.** The buyer checks the file locally against the submitted hash
   on that milestone’s Proof receipt. The verifier separately rehashes each
   reveal against C and checks the linked receipts. A matching file check
   establishes byte equality with the revealed digest.

A reveal demonstrates knowledge of h. The worker may know h without possessing
the file or may have committed to unrelated bytes. It cannot establish delivery,
preview correspondence, authorship or quality. People assess quality. A named
arbiter can act only on a dispute opened while the milestone was still open
and on time.

## Architecture

- `src/lib.rs` — the Soroban contract (Rust, `soroban-sdk` 30, protocol 30).
  One contract holds many latches; escrow uses the token's Stellar Asset
  Contract (the demo uses native XLM on testnet, any SAC token works).
  Latches/receipts live in persistent storage with TTL extension
  (permissionless `bump_latch`/`bump_receipt` keep entries alive); counters
  and the chain head live in instance storage. Events: `created` (funder,
  worker, token, total, milestone count, has-arbiter), `checkpoint`,
  `proven`, `released`/`refunded` (amount + settled milestone indices),
  `dispute_raised`, `dispute_resolved` (bps + both amounts).
- `src/test.rs` — 49 unit tests: create/lock (all stored fields),
  prove→release, wrong-hash rejection, double-release rejection, refund
  after deadline, proven milestone cannot be refunded, receipt-chain
  linkage + independent hash recomputation, checkpoint doesn't unlock,
  only the named worker can submit, invalid params, unknown latch,
  inclusive deadline boundary (proof + checkpoint + dispute), real
  authorization enforcement (auths unmocked, incl. dispute/resolve),
  failed funding leaves no partial latch, chain is global across latches
  with per-latch escrow accounting, duplicate-proof and post-final
  submissions rejected, empty-chain views, lifecycle events emitted once
  and never on failure — plus v2: milestone spec validation (count,
  amounts, deadline order, total overflow), party/arbiter identity rules,
  partial release and partial refund leaving other milestones untouched,
  dispute split exactness (70/30, bps 0/10000, tiny-amount rounding,
  huge-amount overflow safety), dispute auth/timing/freeze rules, mixed
  disputed+expired+proven settlement, fee-on-transfer funding rejected
  and rolled back (mock fee token), checkpoint cap, TTL bump — plus round-11 adversarial additions: equal
  milestone deadlines, a deterministic split-conservation matrix
  (5 amounts × 5 bps values, floor + exact sum every time), cross-latch
  conservation under interleaved release/refund/resolution on one pooled
  balance, and repeat-refund-after-partial moving nothing.
- `demo.py` — scripted end-to-end run on testnet (Python `stellar-sdk`,
  pinned in `requirements.txt`): friendbot-funded funder, worker, and
  arbiter; deploy; latch A (2 milestones, partial then final release),
  latch B (expires unproven → refund), latch C (dispute → 70/30 arbiter
  split). Each run deploys a fresh contract; it refuses to overwrite the
  recorded `demo-output.json` unless `--force` is given (use
  `--out <file>` for a rerun).
- `demo-output.json` — recorded output of the demo run below: tx hashes
  and structured final state (A Released/Released, B Refunded, C Resolved,
  receipt count, chain head).
- `index.html` — overview and recorded testnet outcomes.
- `app/` — create and manage XLM escrows. Disconnected previews use a
  placeholder source and sequence. Only a connected Freighter wallet on
  Stellar testnet can authorize a submission from the app.
- `ui/index.html` — read-only verifier (local Stellar JS SDK 17.5.0,
  Soroban RPC `simulateTransaction` reads, in-browser SHA-256 chain check
  including milestone/bps binding and proof-vs-commitment checks).
- `JUDGE-GUIDE.md` — 2-minute verification path for judges.
- `ROUNDS.md` — the Codex review rounds this code went through, what was
  accepted/rejected, and how each point was verified.

### Contract interface

| Function | Caller | Effect |
|---|---|---|
| `create_latch(funder, worker, token, amount, proof_commitment, deadline, arbiter) -> u64` | funder (auth) | single-milestone latch; locks funds, returns latch id |
| `create_milestone_latch(funder, worker, token, specs, arbiter) -> u64` | funder (auth) | 1–10 milestones; locks the total |
| `create_with_terms(funder, worker, token, specs, arbiter, terms_hash) -> u64` | funder (auth) | locks funds and records the 32-byte terms digest |
| `timeout_dispute(latch_id, milestone_index) -> (i128, i128)` | anyone | executes the fixed split at or after resolve_by |
| `submit_checkpoint(worker, latch_id, checkpoint_hash) -> BytesN<32>` | worker (auth) | appends checkpoint receipt (max 64/latch), returns chain head |
| `submit_proof(worker, latch_id, milestone_index, proof_hash) -> BytesN<32>` | worker (auth) | rejects wrong hash; on match chains proof, milestone → `Proven` |
| `release(latch_id) -> i128` | anyone | pays all proven milestones to worker, returns amount |
| `refund(latch_id) -> i128` | anyone | refunds expired open milestones, returns amount |
| `raise_dispute(caller, latch_id, milestone_index, evidence_hash) -> BytesN<32>` | funder or worker (auth) | freezes an open milestone for the arbiter |
| `resolve_dispute(arbiter, latch_id, milestone_index, worker_bps, ruling_hash) -> (i128, i128)` | named arbiter (auth) | splits a disputed milestone, returns (worker, funder) amounts |
| `bump_latch(latch_id)`, `bump_receipt(index)` | anyone | extend storage TTL ~30 days |
| `get_latch(id)`, `latch_count()`, `get_receipt(i)`, `receipt_count()`, `head_hash()` | views | verifier reads |

## Run it

Prerequisites: Rust ≥ 1.91 with the `wasm32v1-none` target and Stellar CLI
≥ 30 (`stellar contract build` is required with `soroban-sdk` 30).

```bash
rustup target add wasm32v1-none
cargo test                 # 49 unit tests
python3 verify_demo.py      # offline recording consistency, independent of RPC
stellar contract build     # -> target/wasm32v1-none/release/ledgerlatch.wasm
pip install -r requirements.txt && python3 demo.py --out demo-output.local.json   # fresh testnet lifecycle
# Open the locally served verifier on localhost
python3 -m http.server 8080 --bind 127.0.0.1
```

### Run the agent example

```bash
python3 -m pip install -r requirements.txt
python3 agent_job.py --out agent-run.local
```

This signs and submits a new testnet job to the recorded deployment. It
uses local test accounts and Friendbot, generates a versioned CSV, locks
20 test XLM with a terms digest, reveals the digest, compares the file and
releases payment. Use a fresh output folder for a new job. Keep
`demo-keys.json` private. For read-only review, run `python3 verify_demo.py`
instead. The CLI prints a Pages link for after publication. Before publication
open its receipt number on the locally served verifier.

## Testnet deployment (demo run)

[Deployment transaction](https://stellar.expert/explorer/testnet/tx/70d2274ada66d9242d8328892e9884cc6d28b06bc7ca27f31c206e44b7dff29d) · confirmed by testnet RPC at ledger 6,384,559.

Contract: [`CDLFVIZ2VNPSH4RTAEFPITA3XJWSPPEGEJVSZ2MFEZBUWLMN6YUIFBBC`](https://stellar.expert/explorer/testnet/contract/CDLFVIZ2VNPSH4RTAEFPITA3XJWSPPEGEJVSZ2MFEZBUWLMN6YUIFBBC)
Funder: `GDZBBNC765LJB5CFVP2MED2IZTL4XLHGYRD2J2PVLECIHREWELGGT2EH` · Worker: `GDY5ZN3EMIYTABJ3SLCIVKGASEHBMUWX2WDHWWB5I5JPQDUXJ4YU6YOY` · Arbiter: `GBZDNG4SN7ZBB3MQ4NCONOXVQE5NEZAWWU6WYG4GN2CL3JEAN4BUXTZD` · Token: native XLM SAC `CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC`

Demo run: latch A milestones 6 + 4 XLM checkpoint → proof → **partial
release (6 XLM)** → proof → **release (4 XLM)**; latch B 5 XLM expired
unproven → **Refunded**; latch C 3 XLM disputed → arbiter split
**2.1 XLM worker / 0.9 XLM funder**.
The first five receipts end at `a8dedc16afb3a8d7c32b23a28f39b9efe60d4385fd75fcf8d3335c12240680e9`.
The agent job adds the sixth receipt. Recorded head: `40eac454ff1654164e3aad5bc0338cff5a73d638409c8e943474f407cffc889b`

| Step | Transaction | Result |
|---|---|---|
| upload_wasm | [`6ab462c5886b26fc…`](https://stellar.expert/explorer/testnet/tx/6ab462c5886b26fc8e92e5ab42b76049604b72ffe307cfedc0794647718e4114) | wasm hash `fe66e06b…` |
| deploy | [`70d2274ada66d924…`](https://stellar.expert/explorer/testnet/tx/70d2274ada66d9242d8328892e9884cc6d28b06bc7ca27f31c206e44b7dff29d) | contract above |
| create_a | [`21009316b54b4256…`](https://stellar.expert/explorer/testnet/tx/21009316b54b4256477b29f4a252a02265b256f7b07320bdbe543efd8b57012c) | latch 0 |
| create_b | [`79c66aba2c4e3916…`](https://stellar.expert/explorer/testnet/tx/79c66aba2c4e3916e005e0236cfce2a1e23513cbc6c531b20993e1a8214b57c6) | latch 1 |
| create_c | [`ab3bb06f9f040df7…`](https://stellar.expert/explorer/testnet/tx/ab3bb06f9f040df7ed6d01cd3efa1ae9e09672237266ae8ba70e05835e45da29) | latch 2 |
| checkpoint_a | [`cb0fa5c810ebe42b…`](https://stellar.expert/explorer/testnet/tx/cb0fa5c810ebe42b2c7efb0ff2774f198992ed44557c3854063de1987d56d753) | receipt 0 |
| proof_a0 | [`71f4c888cca6236d…`](https://stellar.expert/explorer/testnet/tx/71f4c888cca6236d89910df51c3aa6675d6796ceffd2bd405b5342947fc0ae38) | receipt 1 |
| release_a_partial | [`bb152e6a96bef7fa…`](https://stellar.expert/explorer/testnet/tx/bb152e6a96bef7fabcd4f7ea8187325e2848049b911743fdf758aff766651226) | 60000000 (6 XLM) |
| proof_a1 | [`81957a6126473c1d…`](https://stellar.expert/explorer/testnet/tx/81957a6126473c1d9adfcec7d74de3dcbc9c06e70067400313b31041462fa745) | receipt 2 |
| release_a_final | [`9fba312b6eb53caa…`](https://stellar.expert/explorer/testnet/tx/9fba312b6eb53caa8f46d0fd388b62ed71664849aedf1e22e85a942f01108ffd) | 40000000 (4 XLM) |
| dispute_c | [`193e4c51e4b95a20…`](https://stellar.expert/explorer/testnet/tx/193e4c51e4b95a201eb8e77b7eb2a5954c76410063109968320ecb42c3b5a502) | receipt 3 |
| resolve_c | [`8020232250903956…`](https://stellar.expert/explorer/testnet/tx/802023225090395680c3d71c51fb9005337b6a9d8586e8aa2f626ff11378c152) | [21000000, 9000000] |
| refund_b | [`2a8958a6458ad539…`](https://stellar.expert/explorer/testnet/tx/2a8958a6458ad53981cdcf0eba8bc87c6650b8b7fa43693e32d1aa0354d097c2) | 50000000 (5 XLM) |
| agent lock | [20 XLM](https://stellar.expert/explorer/testnet/tx/0b7da9321fd6893218d53c6329d61ffc2ba07ecc05f1c2d0de5b696521e28f28) | latch 3 |
| agent proof | [CSV digest](https://stellar.expert/explorer/testnet/tx/c03fa2184c76132026a420d9396ce201a169943d56886a8c65deebd3c28ec5b7) | receipt 5 |
| agent release | [20 XLM](https://stellar.expert/explorer/testnet/tx/25f97efcc2be82f4acab3e346c938f31cd83fdcdb4379ad388730975b277751f) | worker paid |

Explorer: https://stellar.expert/explorer/testnet/contract/CDLFVIZ2VNPSH4RTAEFPITA3XJWSPPEGEJVSZ2MFEZBUWLMN6YUIFBBC

## Market fit

The initial customer hypothesis is an agent paying another worker for a
versioned, already-prepared file. A human or service can control either
account. The demo uses SDK transactions on testnet. No autonomous agents,
customer traction, encrypted delivery or production deployment are claimed.

| Alternative | Where it fits | LedgerLatch boundary |
|---|---|---|
| [Approval-based escrow](https://docs.trustlesswork.com/trustless-work/introduction/technology-overview/roles-in-trustless-work) | A reviewer evaluates the work before release. | The reveal itself makes a milestone releasable. Quality-sensitive work needs a separate review process. |
| [x402 payment schemes](https://docs.x402.org/schemes/overview) | Request payments, usage billing or authorization and capture on supported networks. | The unit here is a funded job with a deadline, a public digest and linked evidence. |
| Signer policies | Constrain recipients, fees, limits and retries. | Agent software must enforce its own spend policy and deduplicate job creation. |

Fees can exceed the payout. In this recorded testnet run the worker paid
29.7469968 test XLM for one checkpoint and two proofs on latch A, versus
10 XLM released. These figures are specific to testnet. Check the network
fees before signing. The contract collects no platform fee.

## Tokens / USDC — what is proven, what is not

The contract is token-agnostic: `create_latch` / `create_milestone_latch`
take any Stellar Asset Contract (SAC) address, verify funding by balance
delta, and settle in that token. The recorded demo uses native XLM's SAC
(`CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC`).

To latch **testnet USDC** the same way, a funder would: (1) hold testnet
USDC — a classic Stellar asset, so the funder (and the worker, to receive
payout) needs a trustline to its issuer; (2) derive the SAC address for
that exact `USDC:<issuer>` asset **on testnet** with a Stellar SDK/CLI —
never reuse a mainnet SAC address; (3) pass that SAC address as `token`,
with amounts in 7-decimal base units (1 USDC = 10,000,000). The verifier
page labels amounts XLM only for the native SAC and "token units"
otherwise, and the create preview accepts any SAC address.

What the XLM demo does **not** prove: a USDC trustline flow, testnet USDC
funding, SAC-address selection for USDC, or a complete USDC escrow
lifecycle. No USDC SAC address is claimed here, and no stablecoin latch is
recorded in this submission. A second demo with a self-issued test asset
would only re-prove the generic SAC path, so it was deliberately not
dressed up as a USDC proof.

## Host the verifier (GitHub Pages, zero build)

The three frontends are static and subpath-safe. Serve the repository root
with `python3 -m http.server 8080 --bind 127.0.0.1` and open `http://localhost:8080/`,
`/app/` or `/ui/`. The verifier can also run by itself with the contents of
`ui/` including `ui/assets/`. GitHub Pages serves the root of
`main`. The shared CSS, C6 Release marks and read-only RPC helper live in
`ui/assets/`. All links work under the `/ledgerlatch/` project path.

Live reads need Soroban RPC access. Use HTTPS or localhost for Web Crypto.
The static files include the browser distributions of
`@stellar/stellar-sdk@17.5.0` (dist/stellar-sdk.min.js) and
`@stellar/freighter-api@6.0.2` (build/index.min.js). The latter loads only
on the escrow app. Typography uses Inter via Fontsource. See the [visual references](docs/BRAND.md). See the license files
under `ui/assets/` and `app/`.

![LedgerLatch architecture](docs/architecture.svg)

## Design notes / honest limits

- See [What the reveal establishes](#what-the-reveal-establishes). No
  arbiter means no dispute path. A trusted arbiter controls the entire split
  of disputed funds for seven days. A 50/50 fallback can incentivize a strategic dispute if the referee is unavailable.
- Permissionless `release`/`refund` is deliberate: outcomes are fully
  determined by on-chain state, so neither side can block the other.
- The latch token must be a standard Stellar Asset Contract (or a SEP-41
  token with honest transfer semantics). Creation verifies the balance
  delta, so fee-on-transfer tokens are rejected at funding instead of
  underfunding the escrow; a token that only misbehaves on *outgoing*
  transfers (or rebases balances) is still unsupported. The demo uses
  native XLM's SAC, which moves exact amounts.
- Storage TTLs are extended (~30 days) on every write, including the
  instance storage holding the counters/chain head, so ids cannot be
  reused while latches are active. Anyone can call `bump_latch` /
  `bump_receipt` to keep entries alive. Treat ~30 days from the last write
  or bump as the target lifetime of a latch/receipt entry: a deadline
  set further out, or an entry left untouched longer than that, may be
  archived and need a restore before proof, release, refund, or verifier
  reads can touch it. Funds are not lost by archival, but settlement waits
  for the restore — and the receipt chain is only verifiable while its
  entries stay live.
- Deadlines are inclusive for the worker (and for raising a dispute): a
  proof at exactly `timestamp == deadline` counts; `refund` only opens
  after the deadline. Milestone deadlines must be non-decreasing.
- Checkpoints are capped at 64 per latch; the worker pays the fees for
  each one, so spam is self-funded. There is no cooldown — checkpoints are
  a work log, and the cap bounds storage growth.
- Events are notifications with enough fields to index settlement
  (settled milestone indices, dispute bps and amounts), but the verifier
  UI still reads latch and receipt state directly rather than
  reconstructing from events.
- Testnet only in this submission; no mainnet funds. A mainnet version
  would want an audit and a dispute-window design for subjective-quality
  claims on proven milestones.
