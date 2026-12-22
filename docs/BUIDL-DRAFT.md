# LedgerLatch · DoraHacks BUIDL 55919

Draft for [Stellar Hacks Full Orbit](https://dorahacks.io/build/55919). All amounts use Stellar testnet XLM.

The Pages and main-branch links below are publication targets. Check them after merge before submitting.

## Submission fields

| Field | Value |
|---|---|
| Project | LedgerLatch |
| Tagline | Payment secured. Proof releases it. One job on Stellar testnet. |
| Suggested tags | Stellar, Soroban, payments, escrow, AI agents |
| Website | https://miretti67.github.io/ledgerlatch/ |
| App | https://miretti67.github.io/ledgerlatch/app/ |
| Proof link | https://miretti67.github.io/ledgerlatch/ui/?receipt=5 |
| Verifier | https://miretti67.github.io/ledgerlatch/ui/ |
| Source | https://github.com/miretti67/ledgerlatch |
| Contract | `CDLFVIZ2VNPSH4RTAEFPITA3XJWSPPEGEJVSZ2MFEZBUWLMN6YUIFBBC` |
| Recorded head | `40eac454ff1654164e3aad5bc0338cff5a73d638409c8e943474f407cffc889b` |
| License | MIT |
| Video | Pending a fresh recording with C6 and the verified deployment. |

## Short description

A payer funds one milestone for a worker. The worker reveals the agreed file digest. A match lets anyone release the payment to that worker, without another buyer approval. Both sides can check the same proof link.

## Project description

A payer agent needs a specific CSV export. A worker has it ready. The payer locks XLM for one milestone with a deadline and a commitment, the hash of the file’s hash. Stellar keeps the funds under rules both accounts can verify. The app shows the amount alongside USD and local currency estimates. Test XLM has no cash value.

In Mode A the payer knows the exact file and can calculate the commitment. In Mode B a client reviews a freelancer’s preview and locks a small payment against the supplied commitment. The preview requires trust. An optional terms digest pins the payer’s chosen text without proving worker consent.

In an approval-based escrow such as Trustless Work a reviewer can assess the milestone before payment. LedgerLatch gives agents a precise alternative for fixed outputs. The named worker reveals the inner hash. The Soroban contract hashes its raw bytes, compares the result to the commitment and records the reveal. Copying the public commitment fails. If the check passes, anyone can call release to pay the worker. The proof link lets a third party repeat the check without a wallet.

The worker sends the file separately. The buyer can compare its bytes to the proof locally. A digest can be shared without the file. It cannot prove possession, delivery, quality or the relationship between the preview and the file. People still assess quality. A match immediately closes the dispute window. An optional arbiter can settle disputes opened while the milestone is open and on time. If the referee misses the seven-day deadline, anyone can trigger a 50/50 split. Any odd stroop goes to the payer. Anyone can trigger a refund for an expired open milestone.

## What judges can verify

1. Open [proof #5](https://miretti67.github.io/ledgerlatch/ui/?receipt=5) for the single-milestone agent job. Compare the [CSV](https://miretti67.github.io/ledgerlatch/examples/agent/export.csv) locally and follow the [20 XLM release](https://stellar.expert/explorer/testnet/tx/25f97efcc2be82f4acab3e346c938f31cd83fdcdb4379ad388730975b277751f).
2. The earlier jobs released 6 and 4 XLM on A, refunded 5 XLM on B and resolved C with 2.1 XLM to the worker and 0.9 to the payer. Six linked receipts recompute to the head above. The timeout path was tested with a simulated ledger clock.
3. [Deployment](https://stellar.expert/explorer/testnet/tx/70d2274ada66d9242d8328892e9884cc6d28b06bc7ca27f31c206e44b7dff29d) returned this contract in ledger 6,384,559. [Contract explorer](https://stellar.expert/explorer/testnet/contract/CDLFVIZ2VNPSH4RTAEFPITA3XJWSPPEGEJVSZ2MFEZBUWLMN6YUIFBBC) · [Judge guide](https://github.com/miretti67/ledgerlatch/blob/main/JUDGE-GUIDE.md) · [49 passing tests](https://github.com/miretti67/ledgerlatch/blob/main/src/test.rs).

## Current scope

This is an unaudited testnet prototype. The demo uses SDK accounts. Agent orchestration, spending policies and output evaluation are external. Fees can exceed a milestone payment. The [scripted agent example](../agent_job.py) uses separate test accounts and a sample file.

## Assets

- [C6 Release avatar, 1024 × 1024](avatar.png)
- [Cover, 1600 × 900](banner.png)
- [Social card, 1200 × 630](og-card.png)
- [Original mark](logo.svg) and [wordmark](wordmark.svg)
- Suggested gallery order — landing, escrow setup, proof receipt, full verifier.
