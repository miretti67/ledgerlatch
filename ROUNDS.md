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
