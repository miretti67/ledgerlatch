# LedgerLatch — visual identity (Codex design lead, round 12)

Status: **local draft for owner review — not published anywhere yet.**
This direction supersedes the previous dark navy/brass/teal latch-bolt
identity entirely (owner instruction 22 Dec: Codex does design for
everything, from good references). Assets: `docs/logo.svg`,
`docs/banner.svg`, `docs/og-card.svg` (PNG exports live outside the repo
with the submission assets).

## Concept: "Proof, in the open"

A calm, readable **evidence ledger**: anyone can see what was agreed, what
proof was recorded, and where each testnet payment ended up. The receipt
chain is the central object — agreement → proof → decision → funds —
without decoding a brand metaphor (no padlock, shield, coin, or bolt).

## References, and what each contributed

- **Mercury** — editorial restraint: clear headline, generous whitespace,
  short copy. Credibility without implying traction we don't have.
- **Stripe Dashboard** — tabular figures; saturated colour only ever means
  state (Released / Refunded / Resolved / Disputed / Failed).
- **Ramp** — receipt rows: every receipt is a numbered row with event and
  hash, evidence rather than decoration.
- **Linear** — density with breathing room: thin rules and consistent
  spacing instead of heavy boxes.
- **OrbitAjo** (rival) — proof-first: demo evidence and "what you should
  see" up front (hero demo snapshot + stats strip).
- **OrbitGuard** (rival) — zero-backend live page reading testnet RPC;
  network/testnet context visible near the verifier.
- **Escrow UX patterns** — every escrow card answers: where is the money,
  who acts next, what happens if nobody acts.

## Palette (colour = state only)

| Token | Hex | Role |
|---|---|---|
| Page background | `#F6F7F8` | Main canvas |
| Surface | `#FFFFFF` | Cards, tables, forms |
| Primary text | `#161A20` | Headings, amounts, body |
| Secondary text | `#56616D` | Explanations, labels (≥14px) |
| Border | `#D9DEE4` | Dividers, card edges, inputs |
| Quiet surface | `#EEF1F4` | Hash chips, metadata |
| Released | `#146C43` | Released state only |
| Refunded | `#4B5563` | Refunded state only |
| Resolved | `#6D3BC0` | Resolved state only |
| Pending | `#8A4B08` | Open / action-needed only |
| Failed | `#B42318` | Verification failure, disputes, errors only |

Status always carries a text label, never colour alone. Links are
underlined primary-colour text, so no decorative accent competes.

## Typography

System stacks only (single-file UI, no webfont dependency):
`system-ui, -apple-system, "Segoe UI", sans-serif` for UI/body;
`ui-monospace, SFMono-Regular, Consolas, monospace` for hashes and
technical values. Tabular numerals for amounts/counts. Headlines 600–700
weight, sentence case, mechanism not hype:
*"Milestone escrow, tied to proof."* / *"Payment follows verifiable proof."*

## Logo: receipt-chain mark

A white receipt sheet (20×24 on a 32-unit artboard, notched bottom edge)
holding three vertically ordered nodes on one path — checkpoint → proof →
resolution — each with a short field rule (round-13 critique: the first
converging-dots version read as a share icon). Ink on light; no state colour in the mark. Legible at
32px (header/favicon); scales to 1024px. It must never look like a
padlock, bolt, keyhole, coin, bank, shield, or "secure" badge.

## Banner (1600×900) / OG card (1200×630)

Editorial overview, not a dashboard screenshot: headline + mechanism line
+ unmissable `TESTNET DEMO · NO REAL FUNDS` badge + three factual metrics
(3 demo escrows, 5 receipts, 44/44 tests) left; white receipt-chain panel
right with the five real receipts (checkpoint, proof, proof, dispute,
resolution) and the real head `01c6ae38…0ef4`. Money destinations are
stated (released to worker / refunded to funder / arbiter split). OG card
simplifies to the three escrow outcomes. No invented hashes, users, or
traction; no "verified" claim baked into static art — verification is
what the live page does.

## Frontend rules

1120px content width; 48/24/16px gutters; 16px card radius, 1px borders,
no shadows except the sticky header. Hero is two-column with a demo
snapshot panel; stats strip 4 cells (2×2 on mobile); how-it-works in four
steps (Agree / Submit proof / Check / Resolve); verifier PASS/FAIL is
driven only by the live RPC check, never by the seeded snapshot; latch
cards show amount, destination, state, next action; receipt table becomes
stacked rows at 390px with no page-level horizontal scroll; builders carry
a persistent `UNSIGNED PREVIEW` pill; dark footer carries the trust note.
Focus is a visible 2px ink outline; targets ≥44px; reduced motion
respected.

## Honesty rules (unchanged)

1. Every visual claim must be checkable on testnet or in `cargo test`.
2. "Testnet / no real funds" appears on every surface.
3. Unsigned builders are always labelled unsigned.
4. A reveal proves knowledge of a digest. Never imply file possession,
   handoff or quality is guaranteed.
5. Screenshots show real state; if state changes, re-shoot, don't edit
   pixels.
