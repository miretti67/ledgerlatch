# Judge guide — verify LedgerLatch in ~2 minutes

Stellar Hacks: Full Orbit submission (BUIDL
[dorahacks.io/build/55919](https://dorahacks.io/build/55919)), built during
the hackathon, solo. Everything below is on **Stellar testnet** — no real
funds, no wallet or sign-in needed to verify.

## 1. The deployed contract (30 seconds)

- Contract ID: `CAO7KF4MTL44P3GWHZJNMMKVMQXP7UJFEH5ZX7FGHH7VKEGD7DRG2YF6`
- Explorer: https://stellar.expert/explorer/testnet/contract/CAO7KF4MTL44P3GWHZJNMMKVMQXP7UJFEH5ZX7FGHH7VKEGD7DRG2YF6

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

Use the review branch `design/ledgerlatch-review` locally. Pages serves
main and still points at the superseded contract. Use HTTPS or localhost.

The contract ID is prefilled. Click **Fetch state & verify chain**. The page
reads latch/receipt state via Soroban RPC simulation (read-only) and
recomputes every link in your browser:
`receipt_hash = SHA-256(prev_hash ‖ latch_id ‖ kind ‖ milestone ‖ worker_bps ‖ hash ‖ timestamp)`.

**Expected result (abridged):**

> PASS — Chain integrity verified: 5 receipt(s)… latch A milestones
> Released/Released, latch B Refunded, latch C Resolved as advertised

**Expected chain head hash:**
`01c6ae3825bc0d1cdfc2dbfcd7ffba0b6a1e805fdb91a238aee35774a2940ef4`
(short form `01c6ae38…0ef4`). If the banner or head differs, something is
worth checking. New activity can extend the chain. Receipt 4 (zero-based)
must always match the recorded head above. Each Proof receipt stores h,
and the verifier compares SHA-256 of those 32 bytes with the milestone
commitment. To try the file check, save the exact UTF-8 text
`ledgerlatch demo milestone 0: draft deliverable v1` with no trailing
newline. Compare it locally against receipt 1’s submitted hash.

## 3. Run the tests / rerun the demo

Prerequisites: Rust ≥ 1.91 (tests run on host), Stellar CLI ≥ 30 only for
building the wasm / rerunning the demo.

```bash
cargo test                  # 44 unit tests, expect 44 passed / 0 failed
python3 verify_demo.py      # offline recording consistency, independent of RPC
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
| **Working product (30)** | Live testnet contract above; all three settlement paths (partial release, refund, arbiter dispute split) executed with recorded tx hashes; verifier UI recomputes the chain from RPC in-browser; `cargo test` 44/44; CI badge in README; demo script reruns the whole lifecycle on a fresh contract. |
| **Innovation (25)** | A public commitment C equals SHA-256 of a file digest h. Submitting C verbatim fails. Revealing h enables permissionless release. The linked log binds each proof, checkpoint, dispute and ruling, including the split in basis points. |
| **Market fit (25)** | A small agency previews finished exports and funds a portion per version. Delivery remains separate. The buyer checks the received bytes against the proof receipt. |
| **Code quality (20)** | 44 adversarial tests incl. unmocked-auth and fee-on-transfer rollback; overflow-safe bps math; balance-delta funding check; storage TTL handling with permissionless bumps; events for indexers; MIT `LICENSE`; CI on every push/PR; `ROUNDS.md` documents the review rounds and what was accepted/rejected. |

## Honest limits (also in README)

- A reveal proves knowledge of the digest. It cannot establish possession
  or delivery of the file. Humans assess quality. A named arbiter can
  settle a dispute raised before proof while the milestone is still open
  and on time. No timeout forces the arbiter to respond.
- Testnet only, unaudited, no users yet. The demo escrows native XLM; the
  contract accepts any Stellar Asset Contract token, and README
  "Tokens / USDC" spells out the testnet-USDC route (trustline, derive the
  testnet SAC address, 7-decimal units) — but no stablecoin latch is
  recorded, and the XLM demo does not prove the USDC trustline/funding flow.
- The verifier stays read-only with unsigned create/proof previews.
  To create and manage escrows, serve the repo root and visit `/app/`.
  Connect Freighter on Stellar testnet to sign. Disconnected previews
  are unsigned and never sent.
