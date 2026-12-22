# LedgerLatch

[![CI](https://github.com/miretti67/ledgerlatch/actions/workflows/ci.yml/badge.svg)](https://github.com/miretti67/ledgerlatch/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

**Judges: start with [JUDGE-GUIDE.md](JUDGE-GUIDE.md)** — a 2-minute
verification path (contract ID, expected verifier banner/head hash, test
and demo commands, feature map vs the judging criteria).

Milestone escrow for agent/human freelance work on Stellar, where payment
release is tied to a **proof-hash receipt chain**. Built for Stellar Hacks:
Full Orbit (testnet; no real funds).

**Verify the demo in 30 seconds:** serve the verifier
(`python3 -m http.server -d ui 8080`, then open http://localhost:8080) —
the deployed contract ID is prefilled — and click **Fetch state & verify
chain**. Expected: *"Chain integrity verified: 5 receipt(s)… latch A
milestones Released/Released, latch B Refunded, latch C Resolved as
advertised"*, head hash `54b1b573…a080`. The contract is also on
[stellar.expert](https://stellar.expert/explorer/testnet/contract/CAMJ7JMQAGQXAIMEUKCIDSVUSZFWTPSWTP2VTZ4DHBF5DTFOQNW2DDBP),
the recorded run (tx hashes + structured final state) is in
`demo-output.json`, and `cargo test` runs **42 passing tests**.

The recorded demo exercises every settlement path live on testnet:
**A** two milestones (6 + 4 XLM) — checkpoint → prove milestone 0 →
partial release → prove milestone 1 → release the rest;
**B** one milestone (5 XLM) expires unproven → refunded;
**C** one milestone (3 XLM) with an arbiter — disputed → resolved 70/30.

## Problem

Freelance/agent work paid in crypto usually means one side trusts the other:
the worker delivers and hopes to be paid, or the funder pays upfront and
hopes for delivery. Plain escrow helps, but release still depends on a
custodian or on the funder clicking "approve" — and the history of what was
delivered, and when, lives in chat logs that either side can edit.

## How LedgerLatch works

1. **Create a latch.** The funder locks a token amount in the Soroban
   contract as 1–10 milestones, each with its own amount, SHA-256 hash of
   the agreed deliverable (the *proof commitment*), and deadline — plus an
   optional arbiter both parties agree on up front. Funding is verified by
   balance delta: if the contract's balance doesn't increase by exactly the
   latch total (fee-on-transfer token), creation reverts.
2. **Work in the open.** The worker records progress checkpoint hashes
   (capped at 64 per latch). Every receipt — checkpoint, proof, dispute,
   resolution — is appended to a single global, append-only chain:
   `receipt_hash = SHA-256(prev_hash ‖ latch_id ‖ kind ‖ milestone ‖ worker_bps ‖ hash ‖ timestamp)`.
   Rewriting or reordering history, including a dispute split, breaks every
   later link.
3. **Prove.** The worker submits a milestone's deliverable hash. If it
   doesn't match that milestone's commitment, the contract rejects it and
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
   into the receipt chain. A proven milestone cannot be disputed — the hash
   matched the agreed deliverable — and an expired one cannot either, so a
   dispute can never block a refund that has come due.

Anyone can audit the whole history with the static verifier page
(`ui/index.html`), which reads contract state via Soroban RPC simulation
(read-only, no wallet) and recomputes every link of the chain in the
browser.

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
- `src/test.rs` — 42 unit tests: create/lock (all stored fields),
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
| `submit_checkpoint(worker, latch_id, checkpoint_hash) -> BytesN<32>` | worker (auth) | appends checkpoint receipt (max 64/latch), returns chain head |
| `submit_proof(worker, latch_id, milestone_index, proof_hash) -> BytesN<32>` | worker (auth) | rejects wrong hash; on match chains proof, milestone → `Proven` |
| `release(latch_id) -> i128` | anyone | pays all proven milestones to worker, returns amount |
| `refund(latch_id) -> i128` | anyone | refunds all expired unproven milestones, returns amount |
| `raise_dispute(caller, latch_id, milestone_index, evidence_hash) -> BytesN<32>` | funder or worker (auth) | freezes an open milestone for the arbiter |
| `resolve_dispute(arbiter, latch_id, milestone_index, worker_bps, ruling_hash) -> (i128, i128)` | named arbiter (auth) | splits a disputed milestone, returns (worker, funder) amounts |
| `bump_latch(latch_id)`, `bump_receipt(index)` | anyone | extend storage TTL ~30 days |
| `get_latch(id)`, `latch_count()`, `get_receipt(i)`, `receipt_count()`, `head_hash()` | views | verifier reads |

## Run it

Prerequisites: Rust ≥ 1.91 with the `wasm32v1-none` target and Stellar CLI
≥ 30 (`stellar contract build` is required with `soroban-sdk` 30).

```bash
rustup target add wasm32v1-none
cargo test                 # 42 unit tests
stellar contract build     # -> target/wasm32v1-none/release/ledgerlatch.wasm
pip install -r requirements.txt && python3 demo.py --out demo-output.local.json   # fresh testnet lifecycle
# verifier: serve ui/ statically (or open the file) and click verify
python3 -m http.server -d ui 8080
```

## Testnet deployment (demo run)

Contract: [`CAMJ7JMQAGQXAIMEUKCIDSVUSZFWTPSWTP2VTZ4DHBF5DTFOQNW2DDBP`](https://stellar.expert/explorer/testnet/contract/CAMJ7JMQAGQXAIMEUKCIDSVUSZFWTPSWTP2VTZ4DHBF5DTFOQNW2DDBP)
Funder: `GDO2Y7KEWKBH5HX7UMO72JMS45GWSX45AGWS2ODAH2T4HSSMHHIUMCGZ` · Worker: `GCTBIECS4GAR2AZ6TUEWW6AVQTJUU42UFQZFYLWQIMMKNXLBBZ3RX676` · Arbiter: `GAY3TULFZ22FSS375VMM3JU6YQVG2NVS77EP4W6TCUV5QB7P7752ZETO` · Token: native XLM SAC `CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC`

Demo run: latch A milestones 6 + 4 XLM checkpoint → proof → **partial
release (6 XLM)** → proof → **release (4 XLM)**; latch B 5 XLM expired
unproven → **Refunded**; latch C 3 XLM disputed → arbiter split
**2.1 XLM worker / 0.9 XLM funder**.
Receipt chain head: `54b1b5730a3147502e03a469aec7e64b95094d5dcff67e810e4aa254deeea080`

| Step | Transaction | Result |
|---|---|---|
| upload_wasm | [`8d226fe108a59286…`](https://stellar.expert/explorer/testnet/tx/8d226fe108a59286ca0de8da982087103ca878e5e8df4c0c78bba993b567db81) | wasm hash `9e366ca9…` |
| deploy | [`237fbba02bc818cd…`](https://stellar.expert/explorer/testnet/tx/237fbba02bc818cd5df5fe92ee2b64b52e460ca4d4901fe1ae7a752b652eccbb) | contract above |
| create_a | [`fb3247a0822d88f1…`](https://stellar.expert/explorer/testnet/tx/fb3247a0822d88f14b14ae1fc0d757dc5b1fd916913961c7751a057b1fa67412) | latch 0 |
| create_b | [`a069ecaa87181571…`](https://stellar.expert/explorer/testnet/tx/a069ecaa87181571f0f1a5a5ecb2878b3a95273dca23c875a8124f076e1fb4b5) | latch 1 |
| create_c | [`0c8ccaf5bee88ca5…`](https://stellar.expert/explorer/testnet/tx/0c8ccaf5bee88ca59d657635c25f0dcd3006dbe93688a64fceb954c62879889d) | latch 2 |
| checkpoint_a | [`3299a56dd8e98771…`](https://stellar.expert/explorer/testnet/tx/3299a56dd8e987719fb6274abe59a82f5a9573ff0115365774d518cf27703714) | receipt 0 |
| proof_a0 | [`42a2701d5258b2bb…`](https://stellar.expert/explorer/testnet/tx/42a2701d5258b2bbf6e558275943dfac67dc5f05a3f26cd4a6463408373a5d07) | receipt 1 |
| release_a_partial | [`585ca4b09c03dff7…`](https://stellar.expert/explorer/testnet/tx/585ca4b09c03dff74ee93131dcbddeaaa43209c69b0f539d238ee6cbb5814332) | 60000000 (6 XLM) |
| proof_a1 | [`435d66d193b945fd…`](https://stellar.expert/explorer/testnet/tx/435d66d193b945fda4dba39ae5632900c02b66a75c04a952a9f4d87142f8ab75) | receipt 2 |
| release_a_final | [`5c2394bfb1fff657…`](https://stellar.expert/explorer/testnet/tx/5c2394bfb1fff657eb0c2ea0f8a0c67748f952d61e34b56808c5ecad2bbc2b33) | 40000000 (4 XLM) |
| dispute_c | [`42c4b7856da51c6c…`](https://stellar.expert/explorer/testnet/tx/42c4b7856da51c6c3f5926ecbea220514f72f3869cf902543ee6c29a5bec7a81) | receipt 3 |
| resolve_c | [`4f63d0f2bf23e32e…`](https://stellar.expert/explorer/testnet/tx/4f63d0f2bf23e32e89eb3d629088692c553017195b1947afb0eab5e3b9d5aebe) | [21000000, 9000000] |
| refund_b | [`ea362765fdcd3f64…`](https://stellar.expert/explorer/testnet/tx/ea362765fdcd3f64fad0d84e6aa5fa8ffca17bd16a91407850e7944d8b3ea7a2) | 50000000 (5 XLM) |

Explorer: https://stellar.expert/explorer/testnet/contract/CAMJ7JMQAGQXAIMEUKCIDSVUSZFWTPSWTP2VTZ4DHBF5DTFOQNW2DDBP

## Market fit

**First user (hypothesis, not traction).** A small agency hires a freelance
automation developer for a $300 workflow build, split as two milestones:
$180 for the workflow export, $120 for the handover doc + test run. Before
funding, both sides agree the deliverables as files, so each milestone's
commitment is simply the SHA-256 of the agreed file. The agency locks the
$300 in a latch (priced in a stablecoin, see "Tokens / USDC" below); the
developer can see the money is real before starting, records checkpoint
hashes as work progresses, and the moment a milestone's proof hash matches,
anyone can release that milestone — the agency cannot sit on an "approve"
button, and the developer cannot be paid for a different file than the one
agreed. If a deadline passes unproven, that milestone refunds. If delivery
is partial, the arbiter named at creation splits it, on the record. The
hash proves the agreed artifact arrived; it does not judge whether the
workflow is *good* — that is what agreeing the file (and the arbiter) is
for. This persona is a hypothesis to validate, not a customer: there are
no users, waitlist, or integrations yet.

**Why this wedge first.** Machine-checkable deliverables — code releases,
datasets, report files, signed builds, test results — are exactly where a
hash commitment has no friction, and where strangers (or agents) most need
settlement without trust. Agents are the sharp end: as agents get wallets
and get hired for tasks, "pay on proof of deliverable" is the missing half
of agent payments. Spending guardrails cap what an agent can *spend*;
LedgerLatch settles what a worker — human or agent — gets *paid*, only
when the agreed artifact shows up by the deadline. An agent worker needs
no special casing: it submits checkpoint/proof hashes like anyone else,
and release is permissionless and objective, so neither a human approver
nor a platform has to be awake for earned payment to move.

**Who pays / pricing sketch (illustrative, nothing live).** The funder
locks the milestone amounts up front — that lock is the product. The
contract takes no fee today. A production model to validate: a marketplace
or hosted front-end charges ~1% of released funds (small minimum, capped),
or sells the arbiter seat as a paid dispute service; direct contract use
stays free. No pricing, demand, or production service is established here.

**How it compares** (competitor characterisations from public repos/pages
checked 22 Dec 2026; rivals move fast, re-check before quoting):

| Option | What it does | Gap LedgerLatch fills |
|---|---|---|
| StellarPay Guard (closest direct rival) | Guarded freelance invoices: exact amount/destination fixed on-chain, Freighter UI | No custody/escrow, no milestones, no dispute path (listed as not built) — payment still relies on the payer sending |
| Agent spending guardrails (Veil, OrbitGuard, Tollbooth 402, OrbitMeter cluster) | x402/agent spending caps, allowlists, policy vaults | Authorise *spending*; they don't settle *work* — no milestone escrow, proof-gated release, or receipt chain for deliverables |
| 2-of-2 multisig escrow | Both parties co-sign release | Hostage standoff: either side can refuse to co-sign and freeze funds; no deadlines, milestones, or delivery history |
| Platform escrow (marketplace-held) | Hosted buyer protection + disputes | Custodian + platform fees/rules; history lives in the platform's editable records, and strangers outside the platform can't use it |
| **LedgerLatch** | Milestone escrow, proof-hash-gated permissionless release/refund, optional arbiter bps split, all bound into one hash-chained receipt log | Testnet only, no wallet-ready create flow yet (unsigned previews), no users — see honest limits |

**Why proof-hash escrow instead of trust or multisig.** Trust fails exactly
when the two sides are strangers. LedgerLatch removes the approve button
from the happy path — release and refund are fully determined by on-chain
state (hash matched before deadline → worker; deadline passed unproven →
funder), so neither side can block the other. And unlike a chat log, the
checkpoint / proof / dispute history is hash-chained on-chain, so neither
side can rewrite what was delivered, or when, after the fact.

**Honest limits.** No users, waitlist, or integration yet — this is a
hackathon build on testnet, and the recorded demo escrows XLM (see the
USDC section for exactly what that does and doesn't prove). Agreeing a
deliverable hash up front is real friction for subjective work, and the
arbiter is a trusted party with no discovery or reputation layer yet.
The verifier offers read-only checks and unsigned previews. For a signed
testnet transaction, open the separate escrow app and review the request
in Freighter. This prototype has not been audited for mainnet.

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
with `python3 -m http.server 8080` and open `http://localhost:8080/`,
`/app/` or `/ui/`. The verifier can also run by itself with the contents of
`ui/` including `ui/assets/`. To publish on GitHub Pages:

1. Push the repo (the page must be on the branch you publish).
2. GitHub → repo **Settings → Pages → Build and deployment → Deploy from
   a branch**, select the branch and folder **`/(root)`**, save. (Pages'
   folder selector offers root or `/docs`, not `/ui` — publishing the
   root still serves the `ui/` subdirectory, so no copy or redirect file
   is needed. The committed `.nojekyll` stops Jekyll from processing it.)
3. The verifier is then live at
   `https://<owner>.github.io/<repository>/ui/` — put that URL in the
   submission and at the top of this README once it exists; do not claim
   a live link before step 2 is done.

Live reads need Soroban RPC access. Use HTTPS or localhost for Web Crypto.
The static files include the browser distributions of
`@stellar/stellar-sdk@17.5.0` (dist/stellar-sdk.min.js) and
`@stellar/freighter-api@6.0.2` (build/index.min.js). The latter loads only
on the escrow app. Typography uses Inter via Fontsource. Globe samples
derive from Natural Earth land via world-atlas. See the license files
under `ui/assets/` and `app/`.

![LedgerLatch architecture](docs/architecture.svg)

## Design notes / honest limits

- The commitment is a hash of the deliverable agreed up front. LedgerLatch
  proves *the agreed artifact was delivered by the deadline*; judging
  subjective quality still needs the parties to agree on what hash counts
  (e.g. hash of a spec-conforming file, a signed release, a test report).
  The arbiter path covers the "partially delivered" case, but only for
  milestones the parties chose to put under an arbiter at creation — and an
  arbiter is a trusted party by definition: they can split any disputed
  milestone arbitrarily. No arbiter named = no dispute path, purely
  objective settlement.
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
  or bump as the supported lifetime of a latch/receipt entry: a deadline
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
