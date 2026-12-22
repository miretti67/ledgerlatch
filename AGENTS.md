# AGENTS.md — LedgerLatch

Milestone escrow on Stellar (Soroban) where payment release is tied to a
proof-hash receipt chain. Testnet only; no real funds.

## Verify (fastest first)

1. `JUDGE-GUIDE.md` — 2-minute verification: deployed contract
   `CDLFVIZ2VNPSH4RTAEFPITA3XJWSPPEGEJVSZ2MFEZBUWLMN6YUIFBBC`, expected
   verifier banner and chain head hash.
2. `cargo test` — 49 unit tests (Rust ≥ 1.91, host target; no Stellar CLI
   needed for tests).
3. Verifier UI: `python3 -m http.server 8080 --bind 127.0.0.1`, open
   http://localhost:8080/ui/?receipt=5 for the recorded agent job (read-only
   RPC simulation, no wallet). Static assets, subpath-safe; GitHub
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

- `src/lib.rs` — contract; `src/test.rs` — 49 tests.
- `demo.py` / `demo-output.json` — recorded testnet lifecycle + tx hashes.
- `agent_job.py` signs a fresh testnet job. Use `python3 verify_demo.py` for offline review.
- `ui/index.html` — static receipt-chain verifier.
- `README.md` — design, market fit, honest limits. `ROUNDS.md` — review
  trail. `JUDGE-GUIDE.md` — verification path.

Never commit `demo-keys.json`, `.venv/`, or `target/` (see `.gitignore`).
