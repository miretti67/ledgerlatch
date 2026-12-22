# AGENTS.md — LedgerLatch

Milestone escrow on Stellar (Soroban) where payment release is tied to a
proof-hash receipt chain. Testnet only; no real funds.

## Verify (fastest first)

1. `JUDGE-GUIDE.md` — 2-minute verification: deployed contract
   `CAMJ7JMQAGQXAIMEUKCIDSVUSZFWTPSWTP2VTZ4DHBF5DTFOQNW2DDBP`, expected
   verifier banner and chain head hash.
2. `cargo test` — 42 unit tests (Rust ≥ 1.91, host target; no Stellar CLI
   needed for tests).
3. Verifier UI: `python3 -m http.server -d ui 8080`, open
   http://localhost:8080, click **Fetch state & verify chain** (read-only
   RPC simulation, no wallet). Single static file, subpath-safe; GitHub
   Pages hosting steps are in README "Host the verifier" (publish root,
   page serves at `/ui/`).

## Run the demo

```bash
rustup target add wasm32v1-none
stellar contract build        # Stellar CLI >= 30, soroban-sdk 30
pip install -r requirements.txt
python3 demo.py --out demo-output.local.json
```

Each demo run deploys a fresh contract on testnet with friendbot-funded
accounts and exercises partial release, refund, and arbiter dispute split.
It refuses to overwrite the recorded `demo-output.json` without `--force`.

## Layout

- `src/lib.rs` — contract; `src/test.rs` — 42 tests.
- `demo.py` / `demo-output.json` — recorded testnet lifecycle + tx hashes.
- `ui/index.html` — single-file receipt-chain verifier.
- `README.md` — design, market fit, honest limits. `ROUNDS.md` — review
  trail. `JUDGE-GUIDE.md` — verification path.

Never commit `demo-keys.json`, `.venv/`, or `target/` (see `.gitignore`).
