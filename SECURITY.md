# Security

LedgerLatch is a hackathon submission running on **Stellar testnet only**.
It is unaudited and must not hold real funds without an independent audit
and a mainnet-specific review (storage TTL/archival behaviour, token
assumptions, and dispute-window design for subjective-quality claims).

Known trust assumptions, by design:

- An arbiter named at latch creation is a trusted party: they can split any
  disputed milestone arbitrarily by basis points. No arbiter = no dispute
  path, purely objective settlement.
- The escrow token must be a standard Stellar Asset Contract (or SEP-41
  token with honest transfer semantics). Creation verifies the balance
  delta, so fee-on-transfer tokens are rejected at funding; tokens that
  misbehave only on outgoing transfers or rebase balances are unsupported.
- A successful reveal establishes knowledge of a file digest only. The
  digest can be shared independently of possession, quality or delivery.
  Never use a previously revealed digest, including one posted in a checkpoint.
  Never fund a single-hash deployment. A worker could copy its public value.
- The dispute window ends when a proof is accepted or the deadline passes.
  After seven days without a ruling anyone can submit a fixed 50/50 settlement.
  A party could exploit an unavailable referee by disputing a weak claim.
  Choose a responsive referee. A timeout still needs a caller.
- A terms digest records the payer’s commitment only. Preserve the agreed
  bytes and obtain worker consent separately. Keep local test keys private.

Found a bug? Please open a GitHub issue on this repository describing the
testnet contract ID, latch/milestone involved, and the transaction hash.
Do not send seed phrases or private keys — they are never needed to report
or verify an issue.
