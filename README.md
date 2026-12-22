# LedgerLatch

[![CI](https://github.com/miretti67/ledgerlatch/actions/workflows/ci.yml/badge.svg?branch=design%2Fledgerlatch-review)](https://github.com/miretti67/ledgerlatch/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

**Judges: start with [JUDGE-GUIDE.md](JUDGE-GUIDE.md)** — a 2-minute
verification path (contract ID, expected verifier banner/head hash, test
and demo commands, feature map vs the judging criteria).

Milestone escrow for agent/human freelance work on Stellar, where payment
release is tied to a **proof-hash receipt chain**. Built for Stellar Hacks:
Full Orbit (testnet; no real funds).

**Review build** — use branch `design/ledgerlatch-review` locally. The previous deployment accepted a copied public commitment. Do not fund that deployment. GitHub Pages follows main and does not serve this review branch.

**Verify the demo in 30 seconds:** serve the verifier
(`python3 -m http.server -d ui 8080`, then open http://localhost:8080) —
the deployed contract ID is prefilled — and click **Fetch state & verify
chain**. Expected: *"Chain integrity verified: 5 receipt(s)… latch A
milestones Released/Released, latch B Refunded, latch C Resolved as
advertised"*, head hash `01c6ae38…0ef4`. The contract is also on
[stellar.expert](https://stellar.expert/explorer/testnet/contract/CAO7KF4MTL44P3GWHZJNMMKVMQXP7UJFEH5ZX7FGHH7VKEGD7DRG2YF6),
the recorded run (tx hashes + structured final state) is in
`demo-output.json`, and `cargo test` runs **44 passing tests**.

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
   contract as 1–10 milestones, each with its own amount, hash of the agreed
   file’s hash (the *proof commitment*), and deadline — plus an
   optional arbiter both parties agree on up front. Funding is verified by
   balance delta: if the contract's balance doesn't increase by exactly the
   latch total (fee-on-transfer token), creation reverts.
2. **Work in the open.** The worker records progress checkpoint hashes
   (capped at 64 per latch). Every receipt — checkpoint, proof, dispute,
   resolution — is appended to a single global, append-only chain:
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
   Disputed funds remain frozen until the arbiter acts, even after expiry.

Anyone can audit the whole history with the static verifier page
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
and on time. **Roadmap only** — investigate encrypted delivery with conditional
key reveal for atomic exchange, including ciphertext availability and validity.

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
- `src/test.rs` — 44 unit tests: create/lock (all stored fields),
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
cargo test                 # 44 unit tests
python3 verify_demo.py      # offline recording consistency, independent of RPC
stellar contract build     # -> target/wasm32v1-none/release/ledgerlatch.wasm
pip install -r requirements.txt && python3 demo.py --out demo-output.local.json   # fresh testnet lifecycle
# verifier: serve ui/ statically (or open the file) and click verify
python3 -m http.server -d ui 8080
```

## Testnet deployment (demo run)

Contract: [`CAO7KF4MTL44P3GWHZJNMMKVMQXP7UJFEH5ZX7FGHH7VKEGD7DRG2YF6`](https://stellar.expert/explorer/testnet/contract/CAO7KF4MTL44P3GWHZJNMMKVMQXP7UJFEH5ZX7FGHH7VKEGD7DRG2YF6)
Funder: `GDZBBNC765LJB5CFVP2MED2IZTL4XLHGYRD2J2PVLECIHREWELGGT2EH` · Worker: `GDY5ZN3EMIYTABJ3SLCIVKGASEHBMUWX2WDHWWB5I5JPQDUXJ4YU6YOY` · Arbiter: `GBZDNG4SN7ZBB3MQ4NCONOXVQE5NEZAWWU6WYG4GN2CL3JEAN4BUXTZD` · Token: native XLM SAC `CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC`

Demo run: latch A milestones 6 + 4 XLM checkpoint → proof → **partial
release (6 XLM)** → proof → **release (4 XLM)**; latch B 5 XLM expired
unproven → **Refunded**; latch C 3 XLM disputed → arbiter split
**2.1 XLM worker / 0.9 XLM funder**.
Receipt chain head: `01c6ae3825bc0d1cdfc2dbfcd7ffba0b6a1e805fdb91a238aee35774a2940ef4`

| Step | Transaction | Result |
|---|---|---|
| upload_wasm | [`3c0d6afd08aa41d7…`](https://stellar.expert/explorer/testnet/tx/3c0d6afd08aa41d76a1a3badadebea1bc32c8c3954116c6389fe7fc42fb1ed51) | wasm hash `67c94105…` |
| deploy | [`7b59376a85229dfe…`](https://stellar.expert/explorer/testnet/tx/7b59376a85229dfea48bb3cc4f899d990b033c1286f205e6b7fd5876b67d9754) | contract above |
| create_a | [`be6fa6ef31bde0bf…`](https://stellar.expert/explorer/testnet/tx/be6fa6ef31bde0bf3abf34bcbfbf4138c3d79e04588d17cf8e92650b268bd1a8) | latch 0 |
| create_b | [`57006de734b813b4…`](https://stellar.expert/explorer/testnet/tx/57006de734b813b4fd02932a1d1dfe96660275559246e542ab990f5b964adb43) | latch 1 |
| create_c | [`354d123705c4d1d3…`](https://stellar.expert/explorer/testnet/tx/354d123705c4d1d33d919c41f07c74a5f48d1ee6cee698039e814a4483a76b8c) | latch 2 |
| checkpoint_a | [`d4447c29a41796e1…`](https://stellar.expert/explorer/testnet/tx/d4447c29a41796e125ab15930a4f0bd4a2e2808d1f8df64b8f3663f0c2c6ad62) | receipt 0 |
| proof_a0 | [`171c6c80e65eb9b6…`](https://stellar.expert/explorer/testnet/tx/171c6c80e65eb9b6e65e522037eea0194c102c18617de94457af0efdc866f228) | receipt 1 |
| release_a_partial | [`209bb959e9819543…`](https://stellar.expert/explorer/testnet/tx/209bb959e9819543fe923204a0667c0980f5072e7e13cbe9e3cdc22a2922301a) | 60000000 (6 XLM) |
| proof_a1 | [`ef1a835648da055f…`](https://stellar.expert/explorer/testnet/tx/ef1a835648da055f0b191594c7ecdf85e34cb378abd4cb7722ab2237432e6d5f) | receipt 2 |
| release_a_final | [`fb62b24e26c0e1aa…`](https://stellar.expert/explorer/testnet/tx/fb62b24e26c0e1aa78448afeedaa60736bb703ba0ee359caf1a943f7eb2cd0d7) | 40000000 (4 XLM) |
| dispute_c | [`0f3e79e66fc2679d…`](https://stellar.expert/explorer/testnet/tx/0f3e79e66fc2679d75a2d823a085bfb582efaa64a2e85f4992fb2437937a0451) | receipt 3 |
| resolve_c | [`921774511213cad8…`](https://stellar.expert/explorer/testnet/tx/921774511213cad8448478feefdb19e30c3f9d337eea848295bb9bfe583c2a99) | [21000000, 9000000] |
| refund_b | [`cea3df35fbcda274…`](https://stellar.expert/explorer/testnet/tx/cea3df35fbcda27444ff9d2ada8ec7ed1a808dbc44adc3cf35eaf724b026f2b6) | 50000000 (5 XLM) |

Explorer: https://stellar.expert/explorer/testnet/contract/CAO7KF4MTL44P3GWHZJNMMKVMQXP7UJFEH5ZX7FGHH7VKEGD7DRG2YF6

## Market fit

**First user hypothesis.** An agency previews two already prepared exports
from a freelance developer and funds a small tranche per exact version.
This works best when an artifact already exists and the parties have an
independent handoff channel. A future custom build has no fixed digest yet.
Agree on scope and review off-chain first. Agents also need a separate
evaluator for output correctness. These are hypotheses with no traction claims.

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
| **LedgerLatch** | Milestone escrow, proof-hash-gated permissionless release/refund, optional arbiter bps split, with a log of checkpoints, proofs, disputes and rulings | Testnet only, separate file delivery, no users — see honest limits |

**Why proof-hash escrow instead of trust or multisig.** Trust fails exactly
when the two sides are strangers. LedgerLatch removes the approve button
from the happy path — release and refund are fully determined by on-chain
state (hash matched before deadline → worker; deadline passed unproven →
funder), so neither side can block the other. And unlike a chat log, the
checkpoint / proof / dispute history is hash-chained on-chain, so neither
side can quietly change the recorded reveals or rulings.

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

- See [What the reveal establishes](#what-the-reveal-establishes). No
  arbiter means no dispute path. A trusted arbiter controls the entire split
  of disputed funds and has no resolution deadline.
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
