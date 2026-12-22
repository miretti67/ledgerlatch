# Codex polish rounds — 22 Dec 2026

Five review rounds with Codex (CLI, high reasoning effort, reviewer-via-stdin;
fixes applied and verified by Hugo, not Codex). Baseline: 11/11 tests.
Final: **19/19 tests**. Contract **not redeployed** — no round found a
funds-loss/lock/double-pay bug in the deployed contract
(`CDW235MLKH7KXGGIFSWD2Q2OLZWEP3NM56NVX2NTMUVH65Z4RSE2YHP2`); `src/lib.rs`
changes are doc comments only, so the deployed WASM stays valid.

## Round 1 — contract security/correctness (tests 11 → 12)

Codex points, all verified before applying:

1. **TTL lifetime** — a latch/receipt untouched ~30 days can be archived
   before settlement/reads. Accepted as documentation: README + lib docs now
   state the ~30-day supported lifetime and the bump/restore path. No code
   change (deadline rejection would need redeploy; archival loses no funds).
2. **Arbitrary-token underfunding** — fee-on-transfer/rebasing tokens could
   credit less than `amount`; pooled same-token escrows could mask the
   shortfall. Accepted as documentation: such tokens declared unsupported,
   balance-delta check noted as future work. Demo uses native XLM SAC.
3. **Unbounded checkpoints** — worker can append until deadline. Accepted
   as documented limit (worker pays fees; cap/cooldown = future version).
4. **Incomplete events** — `created` omits worker/token/commitment, no
   checkpoint event. Accepted as documented limit; verifier reads state.
5. Checked-correct by Codex (auth, inclusive deadline boundary,
   final-before-transfer + tx atomicity, overflow impracticality) —
   verified against code; boundary now pinned by a new test
   `deadline_boundary_is_inclusive_for_proof`.

Rejected: nothing outright; redeploy-worthy fixes for 1–4 deliberately
deferred as documented limits (testnet, standard token, no funds at risk).

## Round 2 — test coverage (tests 12 → 19)

All 8 Codex gaps accepted and implemented:

- `authorization_is_actually_required` — `mock_all_auths()` masked
  `require_auth`; test clears auths (`mock_auths(&[])`) and asserts host
  auth failure for unauthenticated create/proof, with positive control.
- `failed_funding_leaves_no_partial_latch` — zero-balance funder, no latch,
  no ID consumed, escrow empty.
- `receipt_chain_is_global_across_latches` — two latches, cross-latch chain
  links, settling one leaves the other's escrow intact.
- `second_proof_and_post_final_work_are_rejected` — duplicate proof /
  checkpoint after Proven and after Released append nothing.
- `no_work_after_refund_and_checkpoint_deadline_boundary` — checkpoint at
  exactly deadline counts, +1s rejected; nothing appends after Refunded.
- `empty_chain_views_and_negative_amount` — zero head hash, missing
  receipt, negative amount rejected.
- `lifecycle_events_are_emitted_once_and_not_on_failure` — per-invocation
  event counts filtered to this contract (SDK 30 `events().all()` is
  last-invocation only; first cumulative version failed for that reason
  and was corrected, not the contract).
- `create_locks_funds_and_stores_latch` extended to assert token, deadline,
  `created_at` (Codex: name claimed more than it checked — correct).

## Round 3 — demo.py (tests 19, unchanged)

Accepted and applied:

1. Rerun overwrote recorded `demo-output.json` with a fresh deployment →
   overwrite guard (`--out` / `--force`); recorded demo protected.
2. `demo-keys.json` plaintext with default perms → created `0600`
   (`os.open` + `O_EXCL`), existing file chmodded `0600`, contents never
   printed. (Keys themselves untouched.)
3. Broad `except Exception` → friendbot on any RPC error → now only
   `AccountNotFoundException` (verified it is what `load_account` raises;
   import path is `stellar_sdk.exceptions`, first attempt wrong and fixed);
   friendbot non-200 now raises.
4. Final state was Python-repr strings → `latch_to_json` structured output;
   committed `demo-output.json` converted in place with values unchanged
   (commitment hashes re-verified against the known demo strings, statuses
   and addresses cross-checked). Tx hashes untouched.
5. Local-clock deadline wait → ledger-time (`get_latest_ledger().close_time`,
   local fallback); latch B deadline now computed right before `create_b`
   (was computed before `create_a`, could go stale — Hugo's catch).
6. Unpinned deps → `requirements.txt` (`stellar-sdk==17.0.2`,
   `requests==2.34.2`, the versions in the demo venv).
7. Contextual errors: missing WASM, invalid keys JSON (no contents),
   Horizon `raise_for_status`, simulation error check in `view`.

Verified: `py_compile`, `--help`, overwrite guard exits 1 without touching
network/keys, `latch_to_json` unit check. Demo not re-run (would deploy a
new contract for no benefit).

## Round 4 — verifier UI (tests 19, unchanged)

Accepted and applied:

1. `innerHTML` interpolation of RPC data → `esc()` on every interpolated
   value incl. error messages. (Codex said "Critical"; calibrated down —
   no URL params, so it needs a malicious/compromised RPC — but fixed.)
2. Banner claimed "Chain verified" for any state → now "Chain integrity
   verified", plus for the recorded demo contract it asserts 2 latches /
   2 receipts / latch 0 Released / latch 1 Refunded.
3. Unknown receipt kind silently encoded as checkpoint → now a
   verification problem.
4. `Number()` precision on u64/i128 → counts via `BigInt` with a 10,000
   entry cap; amount formatted exactly via `BigInt` (7-decimal assumption
   labelled); timestamps guarded against invalid dates.
5. Empty-chain head unchecked → head must equal zero hash when 0 receipts.
6. Receipt index position and latch_id range now checked; missing/archived
   latch/receipt entries reported as problems, not rendered as blank.
7. Per-entry fetch errors name the failing call (`get_latch(i)` etc.) and
   the error banner says "nothing verified"; button disabled while
   fetching; contract/source strkey format validated; `aria-live`,
   table captions and header scopes added.

Rejected: vendoring the Stellar SDK to remove CDN trust (breaks the
single-file design; version is pinned). Mitigated with an on-page trust
note + stellar.expert cross-check link. JS syntax verified with
`node --check` (first `forEach` version broke `await` — caught and fixed
to an indexed loop).

## Round 5 — README + holistic (tests 19, unchanged)

All 4 Codex points accepted: "Verify the demo in 30 seconds" block at the
top with expected banner/head hash and 19-test count; Architecture test
summary updated to the real coverage; Run-it uses
`pip install -r requirements.txt` and `--out demo-output.local.json`;
`requirements.txt` and recorded `demo-output.json` listed in Architecture.
No hosted verifier URL invented (none exists) — instructions serve `ui/`
locally with the contract ID prefilled.

# v2 feature rounds — 22 Dec 2026 (rounds 6–8)

Goal: judge-facing quality beyond the v1 polish — real milestones and an
arbiter path, without breaking the live demo. Unlike rounds 1–5 this
**did redeploy**: new testnet contract
`superseded deployment`, full demo
lifecycle rerun live (partial milestone release, refund, 70/30 dispute
split; 5 receipts, head `previous demo head`). Tests **19 → 38**, all passing.
Stellar CLI 30.1.0 (official release tarball) installed to `~/.local/bin`
to build the WASM (`soroban-sdk` 30 refuses plain `cargo build`).

## Round 6 — design review (before writing v2)

Proposed design sent to Codex; accepted points, all implemented:

1. **Dispute timing rule made explicit** (Codex: as drafted, a late dispute
   could freeze a due refund / earned funds indefinitely). Final rule:
   disputes only on *Open* milestones, up to the deadline inclusive.
   Proven milestones cannot be disputed (hash matched the agreed
   deliverable); expired ones cannot either (refund path governs).
2. **Identity rules**: reject `funder == worker`; arbiter must differ from
   both parties (nobody judges their own dispute); distinct `NoArbiter` /
   `NotParty` / `NotArbiter` errors.
3. **Partial-settlement invariants**: release pays exactly the sum of
   Proven milestones, refund exactly the sum of expired Open ones; success
   if at least one milestone is eligible, error otherwise; amount paid is
   returned and emitted with the settled milestone indices.
4. **Resolution math**: `floor(amount·bps/10000)` via quotient/remainder
   (checked), so huge amounts don't overflow; funder gets the remainder;
   parts always sum to the milestone amount.
5. **Receipt binding**: `milestone_index` and `worker_bps` are fields on
   the receipt *and* inside the hash preimage (`0xFFFFFFFF` sentinel when
   absent), so a dispute split cannot be rewritten; verifier reconstructs
   every preimage. Kinds: Checkpoint 0, Proof 1, Dispute 2, Resolution 3.
6. **Checkpoint rule**: latch-wide, allowed while any milestone is open
   and unexpired, cap 64/latch, no cooldown.
7. **TTL**: `bump_latch`/`bump_receipt` permissionless; documented that a
   latch bump alone doesn't keep receipts alive and entries can expire
   independently.
8. **Balance-delta funding check** on create (fee-on-transfer rejected,
   whole tx reverts). Payout-side fee check deliberately not added: it
   could lock funds in a token that only fees outgoing transfers;
   documented as unsupported instead.
9. **Events/errors**: `Created` carries worker/token/total/count/has-arbiter
   (no `Option<Address>` in event payloads); settlement events carry
   indices; dispute events carry hashes, bps, both amounts; distinct error
   variants for each new failure mode (existing 1–10 meanings kept).
10. Test list from Codex adopted (see Round 7 additions).

## Round 7 — implementation review (tests 35 → 38)

Codex found no critical state-machine/payout bug, auth ordering clean,
Soroban storage/Option/tuple/event shapes sound. Applied:

1. Checkpoint error priority: eligibility (`AlreadyFinal`/`NoOpenMilestone`/
   `DeadlinePassed`) now checked before `CheckpointCapReached`, so status
   errors don't depend on checkpoint history.
2. New test `mixed_disputed_expired_and_proven_milestones_settle_independently`
   (refund/release/resolve each touch only their eligible milestone).
3. New test `tiny_amount_split_rounds_down_to_zero_worker_share`
   (3 units @ 3333 bps → (0, 3)).
4. New test `dispute_and_resolve_require_auth` (auths unmocked).

Not added: malicious-token reentrancy tests (standard-token assumption is
documented; balance-delta check + CEI ordering are the mitigations).

## Round 8 — README / UI / demo review (after live redeploy)

Codex: README claims all backed, no stale v1 text, interface table matches,
cross-file contract ID/head/counts consistent; UI preimage offsets correct,
escaping complete. Applied:

1. UI demo assertion now also compares the head against the advertised
   `previous demo head`, not just counts/statuses.
2. Demo latch-B deadline widened 75s → 90s for rerun robustness on a slow
   testnet (recorded run used 75s; code change only).

Verified independently of Codex: `cargo test` 38/38; `stellar contract
build`; demo lifecycle live on testnet (tx hashes in README /
`demo-output.json`); live receipt chain recomputed from RPC state with the
UI's preimage formula — all 5 links + head match; UI JS `node --check`;
demo overwrite guard still refuses to clobber the recorded output.

## Round 9 — presentation/design (local only, owner review before publish)

Direction change 22 Dec: nothing republishes or uploads until Elijah
reviews screenshots first. Built locally: visual identity (`docs/BRAND.md`,
`docs/logo.svg`, `docs/banner.svg`, `docs/og-card.svg` — latch bolt +
keeper + hash-chain diamonds, ink/brass/teal), branded single-file UI
(hero, stats, how-it-works, auto-running read-only verifier with the same
chain assertions, latch explorer cards, create/prove unsigned-preview
builders with Freighter detection — signing deliberately not wired, never
fakes a transaction), demo script (`docs/DEMO-SCRIPT.md`, 75s).

Codex design critique (stdin reviewer) narrowed references to OrbitAjo,
IntentLock, OrbitGuard, KirimLink and flagged five judge-visible
weaknesses; applied: hero "Live testnet receipts · unsigned builders"
pill, money-destination lines on latch cards/banner, buttons renamed
"Preview create/proof transaction", verifier banner leads with PASS +
receipt count + head hash. Logo tiny-size busyness noted in BRAND.md
(favicon variant = bolt + keeper only).

Verified: UI JS `node --check`; hero rendered headlessly desktop/mobile;
`cargo test --locked` 38/38. Not yet verified: live auto-verify render
and reference-page screenshots — headless network approval timed out;
verifier logic/assertions are unchanged from the previously verified
version. Repo snapshot NOT pushed (hold); GitHub head remains 3e07382.

# Improvement rounds — 22 Dec 2026 (rounds 10–13, LOCAL ONLY)

Owner: "Still improve" + "Codex does design for everything" — Hugo's
graphics superseded entirely. Hold: no repo push, no BUIDL edits, no
uploads. Contract **not redeployed** (no bug found); demo contract
`superseded deployment`, head `previous demo head` unchanged, live state re-read via
RPC simulation (3 latches / 5 receipts / head matches). Tests **38 → 42**.

## Round 10 — market / hosting / USDC (docs)

Codex draft accepted with corrections: first-user hypothesis (small agency
→ freelance automation developer, $180 + $120 milestones against
agreed-file hashes; labelled hypothesis, no traction invented), illustrative
~1%-of-release pricing (nothing live), comparison table vs StellarPay
Guard (invoices, no escrow/milestones/disputes), x402 guardrail cluster,
2-of-2 multisig, platform escrow. Corrected Codex: commitment is agreed
*before* funding (not recorded after), and release is permissionless/
objective (not "human authorises"). Hosting: Pages publishes repo root
(folder selector has no `/ui`), page serves at `/ui/` with no copy/redirect;
`.nojekyll` added; `file://` caveats documented (CDN module +
`crypto.subtle` secure context). USDC: documented precisely (trustline,
derive testnet SAC, 7-decimal units, what XLM demo does not prove, no SAC
address claimed); Codex + Hugo agree a self-issued-asset demo would not
prove USDC, so none was run/dressed up. UI create preview now accepts any
SAC address; explorer labels non-native amounts "token units", not XLM.

## Round 11 — adversarial tests (38 → 42)

Codex proposed 6 gaps from `lib.rs` + test names; verified against bodies:
2 already covered (resolve-after-deadline and checkpoint-while-disputed,
both in `disputed_milestone_is_frozen_until_resolved`) — rejected as
duplicates. Added the 4 genuine ones: `equal_milestone_deadlines_accepted`,
`split_conservation_matrix` (5 amounts × 5 bps, floor + exact sum +
contract drains each iteration, no new crates),
`cross_latch_conservation_interleaved_settlement` (release/refund/resolve
interleaved on one pooled balance, exact unsettled sum each step),
`repeat_refund_after_partial_refund_moves_nothing`. No contract bug found
by Codex or Hugo; `src/lib.rs` untouched, no redeploy.

## Round 12 — Codex design lead: "Proof, in the open"

Fresh reference-led direction specified by Codex, built by Hugo:
Mercury restraint, Stripe tabular/state-only colour, Ramp receipt rows,
Linear density, OrbitAjo proof-first snapshot, OrbitGuard live-testnet
page, escrow-UX money-destination cards. Light evidence ledger
(`#F6F7F8`/`#161A20`, colour = state only), receipt-chain logo (notched
receipt sheet + linked nodes; no padlock/bolt/coin), banner/OG per spec,
frontend rebuilt (hero + demo snapshot, stats strip, 4-step how-it-works,
unsigned-preview pills, dark footer, mobile grids fixed — true 390px
viewport verified no overflow, doc width = inner width). Verifier logic/
assertions untouched; rendering-only script edits (token-unit labels,
copy-head button, receipts anchor, selectable token in create preview).
Deviations: banner rows use real receipt kinds (checkpoint/proof/proof/
dispute/resolution — Codex's Agreement/Release labels didn't match the
chain); panel labelled DEMO STATE, not VERIFIED (static art can't verify).

## Round 13 — Codex critique of built design (screenshots)

Applied: logo interior redrawn as three vertically ordered nodes (first
version read as a share icon), hero lede trimmed to ~35 words, NO
CUSTODIAN pill raised beside the CTA, banner metrics heavier (34px/700).
Rejected with reasons: desktop cards "cut off" was a screenshot crop, not
layout (re-shot); mobile header already 64px/18px wordmark (Codex read the
2× screenshot scale). Codex verdict: direction beats the previous dark
latch-bolt identity for judges; risk is generic-SaaS familiarity, mitigated
by the receipt-chain mark + evidence panels.

Verified: `cargo test --locked` 42/42; UI JS `node --check`; no absolute
local paths (subpath-safe, served from `/ui/` locally); mobile 390/390 no
overflow via CDP device metrics. Not verified: live verifier PASS render in
headless Chrome — CDN/RPC blocked by this VM's proxy in headless (same
network-approval limit as round 9); chain state verified independently
via Python RPC simulation instead. Screenshots/assets for owner review in
`stellar/assets/codex-*` (outside repo). GitHub head remains 3e07382.


## Double-hash commitment review

This deployment supersedes earlier demo references. The public commitment
is SHA-256 of the raw 32-byte digest. The worker reveals the inner digest,
which is logged. Copying the public value fails. Delivery and quality stay
off-chain. 44 tests passed including a binary vector and a copied commitment.
The earlier recording remains in commit dd8cb0e. The following deployment replaces it.

## Release candidate · timeout and agent job

C6 Release, double-hash reveal, seven-day dispute timeout, optional terms digest.
Verified testnet contract `CDLFVIZ2VNPSH4RTAEFPITA3XJWSPPEGEJVSZ2MFEZBUWLMN6YUIFBBC`. The SDK payer/worker job extends
the five-receipt run to six, head `40eac454ff1654164e3aad5bc0338cff5a73d638409c8e943474f407cffc889b`. 49 Rust tests passed.
