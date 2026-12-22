# LedgerLatch — demo video script (75 seconds)

Status: **local draft. Nothing uploaded.** Structure follows the Codex
design round: verifiable outcomes first, feature tour last. Rivals in this
hackathon ship 74–90s videos with a live-demo segment and a test segment;
this matches that bar and beats it on one axis — every number on screen is
recomputed live in the browser, not narrated over a recording.

## Rules

- Real on-chain: verifier fetch + PASS, latch A/B/C outcomes and amounts,
  proof-hash match, `cargo test` output. Screen graphics may highlight,
  zoom and caption — never fabricate a hash, status or balance.
- Say "testnet" in the first 10 seconds and on the end card.
- Say plainly that create/prove signing is not wired in this build
  (unsigned preview). Honesty here is a feature; judges punish fake flows.
- Captions burned in (many judges watch muted). Voiceover lines below are
  written for TTS or a human read at ~150 wpm.

## Shot list

| Time | Shot (exact on-screen action) | Voiceover | Caption |
|---|---|---|---|
| 0–6s | Banner/title card. Mark animates: bolt slides into keeper, diamonds light in sequence. | "LedgerLatch. Milestone escrow on Stellar — payment releases only when the proof hash matches." | LedgerLatch · Stellar testnet |
| 6–16s | Live UI hero → click **Fetch state & verify chain** → PASS banner lands, head hash highlighted. Real RPC fetch, no cut. | "This is the live contract on testnet. The page reads it over RPC and recomputes every receipt link in the browser. Five receipts. Chain verified." | Live testnet · chain recomputed in-browser · PASS |
| 16–34s | Scroll to latch explorer. Cards A, B, C highlighted in turn; amounts and destinations zoomed. | "Three latches, three endings. A: two milestones proven, six plus four XLM paid to the worker. B: deadline passed unproven, five XLM back to the funder. C: disputed, arbiter split two-point-one to the worker, zero-point-nine to the funder." | A released 10 XLM → worker · B refunded 5 XLM → funder · C split 2.1 / 0.9 |
| 34–48s | Receipt chain row → proof receipt for latch A; commitment hash vs submitted hash side by side, match highlighted. Wrong-hash rule stated. | "Release isn't an approve button. The worker submits the deliverable hash; if it doesn't match the commitment, the contract rejects it and records nothing. If it matches, anyone can trigger payout — earned money can't be held hostage." | Wrong hash = rejected, nothing recorded · payout is permissionless |
| 48–59s | Create/prove builders: type deliverable, click **Preview proof transaction**, unsigned XDR appears with its warning label. | "Creating and proving from the browser is preview-only in this build — real hash, real unsigned transaction, clearly labelled. Signing stays in your own wallet." | Unsigned preview · nothing sent |
| 59–68s | Terminal: `cargo test` → 42 passed. Unedited result line held for 2s. | "Forty-two unit tests cover partial release, refund, dispute splits, and the chain itself." | cargo test · 42/42 |
| 68–75s | End card: mark, headline, contract ID, repo + live verifier entry point, "Stellar testnet" pill. | "LedgerLatch. No custodian, no approve-button hostage — just proof, chained. Verify it yourself." | Verify it yourself · testnet contract CAMJ7JMQ…DDBP |

## Production notes

- Record UI at 1440×900 or larger, browser zoom 110–125%, dark UI as-is.
- The verifier fetch takes a few seconds over RPC — keep it in real time
  (it's the credibility beat); fill with the voiceover line, don't cut.
- Motion: bolt-slide logo sting (0.6s), diamond chain lighting left→right
  on the end card, gentle push-ins on cards. No stock footage, no AI
  imagery, no music with lyrics; a quiet pulse/ambient bed under VO.
- First-draft render (slides + captions, no VO) is assembled locally from
  the banner/UI screenshots for timing review; final cut should replace
  the UI stills with the live screen recording above and add VO (parent
  can generate TTS from the lines in this file, or record human VO).
- Export: 1920×1080 MP4 (H.264), captions burned in + sidecar text from
  the Caption column. Thumbnail = banner crop with PASS banner visible.
