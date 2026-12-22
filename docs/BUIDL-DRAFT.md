# LedgerLatch | Stellar Hacks Full Orbit

**Milestone escrow for work you can preview and verify by file.** Built on Soroban, running on Stellar testnet with no real funds.

An agency previews a finished export. The worker shares a commitment, the hash of the file’s hash. The buyer locks a portion in XLM. The worker reveals the inner hash and sends the file separately. A matching reveal makes the milestone releasable by anyone to the designated worker. The buyer can check the received file against the proof receipt locally.

The public commitment alone cannot unlock funds. A reveal proves knowledge of a digest. Possession, delivery and quality require separate checks. People assess quality. Either party can dispute an open milestone with a named arbiter before proof and through its deadline. Disputes freeze payment until the arbiter rules. Open milestones that expire can be refunded.

## Recorded testnet run

- A released 6 XLM, then 4 XLM.
- B expired and refunded 5 XLM.
- C was disputed. The arbiter allocated 2.1 XLM to the worker and 0.9 XLM to the funder.
- Five linked receipts cover a checkpoint, two proofs, a dispute and the ruling. Recomputed chain PASS. Settlement is checked separately against latch state and transaction results.
- Contract `CAO7KF4MTL44P3GWHZJNMMKVMQXP7UJFEH5ZX7FGHH7VKEGD7DRG2YF6`
- Receipt head `01c6ae3825bc0d1cdfc2dbfcd7ffba0b6a1e805fdb91a238aee35774a2940ef4`
- 44/44 Rust tests passed. MIT licensed, unaudited prototype.

[Review source and run instructions](https://github.com/miretti67/ledgerlatch/tree/design/ledgerlatch-review) · [Explorer](https://stellar.expert/explorer/testnet/contract/CAO7KF4MTL44P3GWHZJNMMKVMQXP7UJFEH5ZX7FGHH7VKEGD7DRG2YF6)

Run the review branch locally. Open `/ui/` to verify without signing or `/app/` for Freighter testnet actions.

Roadmap only — encrypted deliverables with key reveal for atomic exchange.
