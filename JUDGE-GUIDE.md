# Judge guide — verify LedgerLatch in ~2 minutes

Stellar Hacks: Full Orbit submission (BUIDL
[dorahacks.io/build/55919](https://dorahacks.io/build/55919)), built during
the hackathon, solo. Everything below is on **Stellar testnet** — no real
funds, no wallet or sign-in needed to verify.

## 1. The deployed contract (30 seconds)

- Contract ID: `CAMJ7JMQAGQXAIMEUKCIDSVUSZFWTPSWTP2VTZ4DHBF5DTFOQNW2DDBP`
- Explorer: https://stellar.expert/explorer/testnet/contract/CAMJ7JMQAGQXAIMEUKCIDSVUSZFWTPSWTP2VTZ4DHBF5DTFOQNW2DDBP

The recorded demo run on that contract exercised **every settlement path**:

| Latch | Setup | Outcome |
|---|---|---|
| A | 2 milestones, 6 + 4 XLM | checkpoint → prove milestone 0 → **partial release 6 XLM** → prove milestone 1 → **release 4 XLM** (Released/Released) |
| B | 1 milestone, 5 XLM, no proof | deadline passed unproven → **Refunded** to funder |
| C | 1 milestone, 3 XLM, arbiter named | disputed → arbiter split **70/30** (2.1 XLM worker / 0.9 XLM funder), status Resolved |

Full transaction table: README "Testnet deployment" section;
machine-readable record (tx hashes + final state): `demo-output.json`.

## 2. Recompute the receipt chain yourself (1 minute)

```bash
python3 -m http.server -d ui 8080   # then open http://localhost:8080
```

The page is a single static file with no build step and works from any
subpath; once the maintainer enables GitHub Pages (Settings → Pages →
Deploy from a branch → `/(root)`), the same page is live at
`https://<owner>.github.io/<repository>/ui/` with nothing to copy.
Until that step is done there is no hosted link — use the local serve
above. Opening via `file://` is unreliable (CDN module + `crypto.subtle`
secure-context rules).

The contract ID is prefilled. Click **Fetch state & verify chain**. The page
reads latch/receipt state via Soroban RPC simulation (read-only) and
recomputes every link in your browser:
`receipt_hash = SHA-256(prev_hash ‖ latch_id ‖ kind ‖ milestone ‖ worker_bps ‖ hash ‖ timestamp)`.

**Expected result, verbatim banner:**

> PASS — Chain integrity verified: 5 receipt(s)… latch A milestones
> Released/Released, latch B Refunded, latch C Resolved as advertised

**Expected chain head hash:**
`54b1b5730a3147502e03a469aec7e64b95094d5dcff67e810e4aa254deeea080`
(short form `54b1b573…a080`). If the banner or head differs, something is
wrong — that is the point of the check.

## 3. Run the tests / rerun the demo

Prerequisites: Rust ≥ 1.91 (tests run on host), Stellar CLI ≥ 30 only for
building the wasm / rerunning the demo.

```bash
cargo test                  # 42 unit tests, expect 42 passed / 0 failed
rustup target add wasm32v1-none
stellar contract build      # -> target/wasm32v1-none/release/ledgerlatch.wasm
pip install -r requirements.txt
python3 demo.py --out demo-output.local.json   # fresh testnet lifecycle, new contract
```

The test suite attacks the contract, not just the happy path: wrong-hash
rejection, double payout, proven milestone cannot be refunded, dispute
after expiry / on a proven milestone, fee-on-transfer funding rollback,
unmocked authorization, bps edge cases (0, 10000, tiny amounts, overflow),
checkpoint cap, mixed disputed+expired+proven settlement. See
`src/test.rs` and the review trail in `ROUNDS.md`.

## 4. Feature map vs judging criteria

| Criterion | What to look at |
|---|---|
| **Working product (30)** | Live testnet contract above; all three settlement paths (partial release, refund, arbiter dispute split) executed with recorded tx hashes; verifier UI recomputes the chain from RPC in-browser; `cargo test` 42/42; CI badge in README; demo script reruns the whole lifecycle on a fresh contract. |
| **Innovation (25)** | Release is tied to an objective **proof-hash commitment**, not a custodian or an "approve" click: anyone can trigger payout of proven milestones, so earned payment can't be held hostage. Every checkpoint/proof/dispute/resolution — including the dispute split's milestone index and bps — is bound into one global hash-chained receipt log, so history can't be rewritten or reordered. |
| **Market fit (25)** | First-user hypothesis: a small agency paying a freelance automation developer $180 + $120 milestones against agreed-file hashes; agent/human work marketplaces where deliverables are machine-checkable. README "Market fit" has the comparison table (StellarPay Guard invoices, x402 guardrail cluster, multisig, platform escrow), an illustrative ~1%-of-release pricing sketch (nothing live), and honest limits (no users yet, testnet only). |
| **Code quality (20)** | 42 adversarial tests incl. unmocked-auth and fee-on-transfer rollback; overflow-safe bps math; balance-delta funding check; storage TTL handling with permissionless bumps; events for indexers; MIT `LICENSE`; CI on every push/PR; `ROUNDS.md` documents the review rounds and what was accepted/rejected. |

## Honest limits (also in README)

- A proof hash proves the **agreed artifact** was delivered by the deadline;
  it does not judge subjective quality. The arbiter path covers partial
  delivery, and an arbiter is a trusted party by definition.
- Testnet only, unaudited, no users yet. The demo escrows native XLM; the
  contract accepts any Stellar Asset Contract token, and README
  "Tokens / USDC" spells out the testnet-USDC route (trustline, derive the
  testnet SAC address, 7-decimal units) — but no stablecoin latch is
  recorded, and the XLM demo does not prove the USDC trustline/funding flow.
- The verifier UI is read-only with unsigned create/proof previews — there
  is no signing wallet UI for creating a latch yet; creation is via the
  contract interface / demo script.
