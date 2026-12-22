//! LedgerLatch — milestone escrow for agent/human freelance work on Stellar.
//!
//! A funder locks a token amount into a "latch" naming a worker, one or more
//! milestones (each with its own amount, a commitment to the agreed
//! deliverable digest, and deadline), and optionally an arbiter. The worker
//! records progress as checkpoint receipts and finally submits each
//! milestone's deliverable hash. Every receipt — checkpoint, proof, dispute,
//! resolution — is appended to a single global, append-only chain where each
//! receipt hashes the previous one, so the work history cannot be quietly
//! rewritten or reordered.
//!
//! - Matching proof -> that milestone becomes `Proven`; anyone may call
//!   `release` to pay out all proven milestones (the proof check is
//!   objective, so the funder cannot hold the worker hostage by refusing to
//!   click). Milestones settle independently: partial release/refund is the
//!   normal path, not an exception.
//! - No matching proof by a milestone's deadline -> anyone may call `refund`
//!   to return all expired, unproven milestones to the funder. Deadlines are
//!   inclusive for the worker: a proof at `timestamp == deadline` counts,
//!   and refund only opens after.
//! - Disputes (only if an arbiter was named at creation): either party may
//!   dispute an *open* milestone up to its deadline, freezing it; the arbiter
//!   has seven days to rule. At timeout anyone can trigger a 50/50 split.
//!   A proven milestone cannot be disputed —
//!   the reveal only establishes knowledge of the digest — and an
//!   expired milestone cannot be disputed either, so a dispute can never be
//!   used to block a refund that has already come due.
//! - Funding is verified by balance delta: the contract's token balance must
//!   increase by exactly the latch total, so fee-on-transfer tokens are
//!   rejected at creation instead of silently underfunding the escrow.
//!
//! Assumptions (see README "Design notes"): the token must be a standard
//! Stellar Asset Contract / SEP-41 token. Storage TTLs are extended ~30 days
//! on every write, and anyone may call `bump_latch` / `bump_receipt` to keep
//! entries alive; an entry left untouched longer than that may be archived
//! and need a restore before it can be read or settled (funds are not lost).

#![no_std]

use soroban_sdk::{
    contract, contracterror, contractevent, contractimpl, contracttype, token, vec, Address,
    Bytes, BytesN, Env, Vec,
};

/// ~30 days of ledgers (5s/ledger), used for storage TTL extension.
const TTL_THRESHOLD: u32 = 100_000;
const TTL_EXTEND_TO: u32 = 518_400;
/// Bounds that keep a latch's storage entry and the receipt log sane.
const MAX_MILESTONES: u32 = 10;
const MAX_CHECKPOINTS: u32 = 64;
const REFEREE_WINDOW: u64 = 7 * 24 * 60 * 60;
const DEFAULT_WORKER_BPS: u32 = 5_000;

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum Error {
    LatchNotFound = 1,
    InvalidAmount = 2,
    InvalidDeadline = 3,
    NotWorker = 4,
    WrongProof = 5,
    DeadlinePassed = 6,
    DeadlineNotReached = 7,
    NotProven = 8,
    AlreadyFinal = 9,
    ProofAlreadySubmitted = 10,
    InvalidMilestoneCount = 11,
    MilestoneNotFound = 12,
    NoArbiter = 13,
    NotParty = 14,
    NotArbiter = 15,
    InvalidBps = 16,
    CheckpointCapReached = 17,
    Underfunded = 18,
    InvalidParties = 19,
    MilestoneDisputed = 20,
    Overflow = 21,
    ReceiptNotFound = 22,
    NoOpenMilestone = 23,
    DeadlinesNotIncreasing = 24,
    NotDisputed = 25,
    RefereeWindowOpen = 26,
    RefereeWindowClosed = 27,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MilestoneStatus {
    /// Funded, waiting for a matching proof.
    Open,
    /// Matching proof recorded in the receipt chain; releasable.
    Proven,
    /// Paid out to the worker. Final.
    Released,
    /// Returned to the funder after the deadline. Final.
    Refunded,
    /// Frozen pending a referee ruling or timeout settlement.
    Disputed,
    /// Split between worker and funder by a ruling or timeout. Final.
    Resolved,
}

impl MilestoneStatus {
    fn is_final(&self) -> bool {
        matches!(
            self,
            MilestoneStatus::Released | MilestoneStatus::Refunded | MilestoneStatus::Resolved
        )
    }
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ReceiptKind {
    /// Progress checkpoint hash recorded by the worker (does not unlock).
    Checkpoint,
    /// Inner digest opening a milestone commitment (unlocks release).
    Proof,
    /// Evidence hash supplied by the party raising a dispute.
    Dispute,
    /// Ruling hash supplied by the arbiter when splitting a milestone.
    Resolution,
    /// Permissionless default settlement after the referee window.
    Timeout,
}

/// What the funder specifies per milestone at creation.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MilestoneSpec {
    pub amount: i128,
    /// SHA-256(SHA-256(deliverable bytes)). Pass only this outer digest at creation.
    pub proof_commitment: BytesN<32>,
    /// Ledger timestamp (seconds) by which proof must be submitted.
    pub deadline: u64,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Milestone {
    pub amount: i128,
    pub proof_commitment: BytesN<32>,
    pub deadline: u64,
    pub status: MilestoneStatus,
    /// Inclusive first ledger timestamp for timeout settlement.
    pub resolve_by: Option<u64>,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Latch {
    pub funder: Address,
    pub worker: Address,
    pub token: Address,
    pub milestones: Vec<Milestone>,
    /// Optional dispute arbiter, chosen by both parties at creation. Must
    /// differ from funder and worker so nobody judges their own dispute.
    pub arbiter: Option<Address>,
    pub checkpoint_count: u32,
    pub created_at: u64,
    /// Optional digest of the exact off-chain terms supplied by the payer.
    pub terms_hash: Option<BytesN<32>>,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Receipt {
    pub index: u64,
    pub latch_id: u64,
    pub kind: ReceiptKind,
    /// Milestone this receipt concerns; `None` for latch-wide checkpoints.
    pub milestone_index: Option<u32>,
    /// Worker's share in basis points; only set on resolution receipts, and
    /// bound into the receipt hash so the split cannot be rewritten.
    pub worker_bps: Option<u32>,
    /// The hash submitted (checkpoint / deliverable / evidence / ruling).
    pub hash: BytesN<32>,
    /// `receipt_hash` of the previous receipt (32 zero bytes for genesis).
    pub prev_hash: BytesN<32>,
    /// SHA-256(prev_hash || latch_id_be64 || kind_byte
    ///         || milestone_index_be32_or_FFFFFFFF || worker_bps_be32_or_FFFFFFFF
    ///         || hash || timestamp_be64).
    pub receipt_hash: BytesN<32>,
    pub timestamp: u64,
}

#[contracttype]
#[derive(Clone)]
enum DataKey {
    Latch(u64),
    Receipt(u64),
    LatchCount,
    ReceiptCount,
    HeadHash,
}

#[contractevent]
pub struct Created {
    #[topic]
    pub latch_id: u64,
    pub funder: Address,
    pub worker: Address,
    pub token: Address,
    pub total_amount: i128,
    pub milestone_count: u32,
    pub has_arbiter: bool,
}

#[contractevent]
pub struct Checkpoint {
    #[topic]
    pub latch_id: u64,
    pub receipt_hash: BytesN<32>,
    pub checkpoint_count: u32,
}

#[contractevent]
pub struct Proven {
    #[topic]
    pub latch_id: u64,
    pub milestone_index: u32,
    pub receipt_hash: BytesN<32>,
}

#[contractevent]
pub struct Released {
    #[topic]
    pub latch_id: u64,
    pub worker: Address,
    pub amount: i128,
    pub milestone_indices: Vec<u32>,
}

#[contractevent]
pub struct Refunded {
    #[topic]
    pub latch_id: u64,
    pub funder: Address,
    pub amount: i128,
    pub milestone_indices: Vec<u32>,
}

#[contractevent]
pub struct DisputeRaised {
    #[topic]
    pub latch_id: u64,
    pub milestone_index: u32,
    pub raised_by: Address,
    pub evidence_hash: BytesN<32>,
    pub receipt_hash: BytesN<32>,
}

#[contractevent]
pub struct DisputeResolved {
    #[topic]
    pub latch_id: u64,
    pub milestone_index: u32,
    pub worker_bps: u32,
    pub worker_amount: i128,
    pub funder_amount: i128,
    pub timed_out: bool,
    pub receipt_hash: BytesN<32>,
}

#[contract]
pub struct LedgerLatch;

#[contractimpl]
impl LedgerLatch {
    /// Create a single-milestone latch and lock `amount` of `token` from
    /// `funder` in escrow. Returns the latch id.
    pub fn create_latch(
        env: Env,
        funder: Address,
        worker: Address,
        token: Address,
        amount: i128,
        proof_commitment: BytesN<32>,
        deadline: u64,
        arbiter: Option<Address>,
    ) -> Result<u64, Error> {
        let specs = vec![
            &env,
            MilestoneSpec {
                amount,
                proof_commitment,
                deadline,
            },
        ];
        Self::create(env, funder, worker, token, specs, arbiter, None)
    }

    /// Create a multi-milestone latch (1..=10 milestones, deadlines
    /// non-decreasing) and lock the summed amount in escrow. Each milestone
    /// later proves, releases, refunds, or is disputed independently.
    /// Returns the latch id.
    pub fn create_milestone_latch(
        env: Env,
        funder: Address,
        worker: Address,
        token: Address,
        specs: Vec<MilestoneSpec>,
        arbiter: Option<Address>,
    ) -> Result<u64, Error> {
        Self::create(env, funder, worker, token, specs, arbiter, None)
    }

    /// Commit to terms without uploading the text or changing the original entry points.
    pub fn create_with_terms(
        env: Env,
        funder: Address,
        worker: Address,
        token: Address,
        specs: Vec<MilestoneSpec>,
        arbiter: Option<Address>,
        terms_hash: BytesN<32>,
    ) -> Result<u64, Error> {
        Self::create(env, funder, worker, token, specs, arbiter, Some(terms_hash))
    }

    fn create(
        env: Env,
        funder: Address,
        worker: Address,
        token: Address,
        specs: Vec<MilestoneSpec>,
        arbiter: Option<Address>,
        terms_hash: Option<BytesN<32>>,
    ) -> Result<u64, Error> {
        funder.require_auth();
        if funder == worker {
            return Err(Error::InvalidParties);
        }
        if let Some(a) = &arbiter {
            if *a == funder || *a == worker {
                return Err(Error::InvalidParties);
            }
        }
        let count = specs.len();
        if count == 0 || count > MAX_MILESTONES {
            return Err(Error::InvalidMilestoneCount);
        }
        let now = env.ledger().timestamp();
        let mut total: i128 = 0;
        let mut prev_deadline: u64 = 0;
        let mut milestones = Vec::new(&env);
        for spec in specs.iter() {
            if spec.amount <= 0 {
                return Err(Error::InvalidAmount);
            }
            if spec.deadline <= now {
                return Err(Error::InvalidDeadline);
            }
            if spec.deadline < prev_deadline {
                return Err(Error::DeadlinesNotIncreasing);
            }
            prev_deadline = spec.deadline;
            total = total.checked_add(spec.amount).ok_or(Error::Overflow)?;
            milestones.push_back(Milestone {
                amount: spec.amount,
                proof_commitment: spec.proof_commitment.clone(),
                deadline: spec.deadline,
                status: MilestoneStatus::Open,
                resolve_by: None,
            });
        }

        // Lock the funds, then verify by balance delta that the full total
        // actually arrived. A fee-on-transfer token credits less than
        // `total`; returning an error here reverts the whole transaction,
        // transfer included, so no underfunded latch can exist.
        let token_client = token::Client::new(&env, &token);
        let contract = env.current_contract_address();
        let balance_before = token_client.balance(&contract);
        token_client.transfer(&funder, &contract, &total);
        let balance_after = token_client.balance(&contract);
        if balance_after.checked_sub(balance_before) != Some(total) {
            return Err(Error::Underfunded);
        }

        let id = Self::latch_count(env.clone());
        let latch = Latch {
            funder: funder.clone(),
            worker: worker.clone(),
            token: token.clone(),
            milestones,
            arbiter: arbiter.clone(),
            checkpoint_count: 0,
            created_at: now,
            terms_hash,
        };
        Self::save_latch(&env, id, &latch);
        env.storage().instance().set(&DataKey::LatchCount, &(id + 1));
        Created {
            latch_id: id,
            funder,
            worker,
            token,
            total_amount: total,
            milestone_count: count,
            has_arbiter: arbiter.is_some(),
        }
        .publish(&env);
        Ok(id)
    }

    /// Worker records a progress checkpoint hash in the receipt chain.
    /// Checkpoints build the tamper-evident work history; they do not unlock
    /// payment. Allowed while at least one milestone is still open and
    /// unexpired, up to a per-latch cap. Returns the new chain head.
    pub fn submit_checkpoint(
        env: Env,
        worker: Address,
        latch_id: u64,
        checkpoint_hash: BytesN<32>,
    ) -> Result<BytesN<32>, Error> {
        let mut latch = Self::load_latch(&env, latch_id)?;
        Self::require_worker(&latch, &worker)?;
        worker.require_auth();
        let now = env.ledger().timestamp();
        let mut any_open = false;
        let mut any_open_unexpired = false;
        let mut all_final = true;
        for m in latch.milestones.iter() {
            if !m.status.is_final() {
                all_final = false;
            }
            if m.status == MilestoneStatus::Open {
                any_open = true;
                if now <= m.deadline {
                    any_open_unexpired = true;
                }
            }
        }
        if all_final {
            return Err(Error::AlreadyFinal);
        }
        if !any_open {
            return Err(Error::NoOpenMilestone);
        }
        if !any_open_unexpired {
            return Err(Error::DeadlinePassed);
        }
        if latch.checkpoint_count >= MAX_CHECKPOINTS {
            return Err(Error::CheckpointCapReached);
        }
        latch.checkpoint_count += 1;
        let checkpoint_count = latch.checkpoint_count;
        Self::save_latch(&env, latch_id, &latch);
        let head = Self::append_receipt(
            &env,
            latch_id,
            ReceiptKind::Checkpoint,
            None,
            None,
            checkpoint_hash,
        );
        Checkpoint {
            latch_id,
            receipt_hash: head.clone(),
            checkpoint_count,
        }
        .publish(&env);
        Ok(head)
    }

    /// The worker reveals h = SHA-256(deliverable bytes). Its SHA-256 must
    /// equal the public commitment. An invalid reveal is rejected and nothing is
    /// recorded. On a match the proof is chained into the receipt log and
    /// the milestone becomes `Proven`. Returns the new chain head.
    pub fn submit_proof(
        env: Env,
        worker: Address,
        latch_id: u64,
        milestone_index: u32,
        proof_hash: BytesN<32>,
    ) -> Result<BytesN<32>, Error> {
        let mut latch = Self::load_latch(&env, latch_id)?;
        Self::require_worker(&latch, &worker)?;
        worker.require_auth();
        let mut milestone = Self::milestone(&latch, milestone_index)?;
        match milestone.status {
            MilestoneStatus::Open => {}
            MilestoneStatus::Proven => return Err(Error::ProofAlreadySubmitted),
            MilestoneStatus::Disputed => return Err(Error::MilestoneDisputed),
            MilestoneStatus::Released
            | MilestoneStatus::Refunded
            | MilestoneStatus::Resolved => return Err(Error::AlreadyFinal),
        }
        if env.ledger().timestamp() > milestone.deadline {
            return Err(Error::DeadlinePassed);
        }
        // Hash the raw 32-byte reveal, never its hexadecimal representation.
        // The receipt records the reveal so a reader can repeat this check.
        let commitment: BytesN<32> = env.crypto().sha256(&Bytes::from_slice(&env, &proof_hash.to_array())).into();
        if commitment != milestone.proof_commitment {
            return Err(Error::WrongProof);
        }

        let head = Self::append_receipt(
            &env,
            latch_id,
            ReceiptKind::Proof,
            Some(milestone_index),
            None,
            proof_hash,
        );
        milestone.status = MilestoneStatus::Proven;
        latch.milestones.set(milestone_index, milestone);
        Self::save_latch(&env, latch_id, &latch);
        Proven {
            latch_id,
            milestone_index,
            receipt_hash: head.clone(),
        }
        .publish(&env);
        Ok(head)
    }

    /// Pay every proven milestone to the worker; returns the amount paid.
    /// Permissionless by design: the proof check is objective, so neither
    /// party can block a payout that has been earned. Milestones that are
    /// not proven are untouched.
    pub fn release(env: Env, latch_id: u64) -> Result<i128, Error> {
        let mut latch = Self::load_latch(&env, latch_id)?;
        let mut indices = Vec::new(&env);
        let mut total: i128 = 0;
        let mut all_final = true;
        for (i, m) in latch.milestones.iter().enumerate() {
            if !m.status.is_final() {
                all_final = false;
            }
            if m.status == MilestoneStatus::Proven {
                indices.push_back(i as u32);
                total = total.checked_add(m.amount).ok_or(Error::Overflow)?;
            }
        }
        if indices.is_empty() {
            return Err(if all_final {
                Error::AlreadyFinal
            } else {
                Error::NotProven
            });
        }
        // Mark final before paying out (checks-effects-interactions).
        for i in indices.iter() {
            let mut m = latch.milestones.get(i).unwrap();
            m.status = MilestoneStatus::Released;
            latch.milestones.set(i, m);
        }
        Self::save_latch(&env, latch_id, &latch);
        token::Client::new(&env, &latch.token).transfer(
            &env.current_contract_address(),
            &latch.worker,
            &total,
        );
        Released {
            latch_id,
            worker: latch.worker.clone(),
            amount: total,
            milestone_indices: indices,
        }
        .publish(&env);
        Ok(total)
    }

    /// Return every expired, unproven milestone to the funder; returns the
    /// amount refunded. Permissionless: the outcome is fully determined by
    /// on-chain state. Proven milestones are never refunded here, and a
    /// disputed milestone settles only by ruling or the timeout split.
    pub fn refund(env: Env, latch_id: u64) -> Result<i128, Error> {
        let mut latch = Self::load_latch(&env, latch_id)?;
        let now = env.ledger().timestamp();
        let mut indices = Vec::new(&env);
        let mut total: i128 = 0;
        let mut all_final = true;
        let mut any_open = false;
        let mut any_disputed = false;
        for (i, m) in latch.milestones.iter().enumerate() {
            if !m.status.is_final() {
                all_final = false;
            }
            match m.status {
                MilestoneStatus::Open => {
                    any_open = true;
                    if now > m.deadline {
                        indices.push_back(i as u32);
                        total = total.checked_add(m.amount).ok_or(Error::Overflow)?;
                    }
                }
                MilestoneStatus::Disputed => any_disputed = true,
                _ => {}
            }
        }
        if indices.is_empty() {
            return Err(if all_final {
                Error::AlreadyFinal
            } else if any_open {
                Error::DeadlineNotReached
            } else if any_disputed {
                Error::MilestoneDisputed
            } else {
                // Only proven milestones remain; they can never be refunded.
                Error::ProofAlreadySubmitted
            });
        }
        for i in indices.iter() {
            let mut m = latch.milestones.get(i).unwrap();
            m.status = MilestoneStatus::Refunded;
            latch.milestones.set(i, m);
        }
        Self::save_latch(&env, latch_id, &latch);
        token::Client::new(&env, &latch.token).transfer(
            &env.current_contract_address(),
            &latch.funder,
            &total,
        );
        Refunded {
            latch_id,
            funder: latch.funder.clone(),
            amount: total,
            milestone_indices: indices,
        }
        .publish(&env);
        Ok(total)
    }

    /// Either party disputes an open milestone (only if an arbiter was named
    /// at creation, and only up to the milestone's deadline). The milestone
    /// freezes — no proof, release, or refund — until a ruling or timeout
    /// settlement. The evidence hash is chained into the receipt log. Returns the
    /// new chain head.
    pub fn raise_dispute(
        env: Env,
        caller: Address,
        latch_id: u64,
        milestone_index: u32,
        evidence_hash: BytesN<32>,
    ) -> Result<BytesN<32>, Error> {
        let mut latch = Self::load_latch(&env, latch_id)?;
        if latch.arbiter.is_none() {
            return Err(Error::NoArbiter);
        }
        if caller != latch.funder && caller != latch.worker {
            return Err(Error::NotParty);
        }
        caller.require_auth();
        let mut milestone = Self::milestone(&latch, milestone_index)?;
        match milestone.status {
            MilestoneStatus::Open => {}
            MilestoneStatus::Proven => return Err(Error::ProofAlreadySubmitted),
            MilestoneStatus::Disputed => return Err(Error::MilestoneDisputed),
            MilestoneStatus::Released
            | MilestoneStatus::Refunded
            | MilestoneStatus::Resolved => return Err(Error::AlreadyFinal),
        }
        if env.ledger().timestamp() > milestone.deadline {
            // After the deadline the refund path governs; a late dispute
            // must not freeze money that is already due back.
            return Err(Error::DeadlinePassed);
        }
        milestone.resolve_by = Some(
            env.ledger().timestamp().checked_add(REFEREE_WINDOW).ok_or(Error::Overflow)?
        );
        milestone.status = MilestoneStatus::Disputed;
        latch.milestones.set(milestone_index, milestone);
        Self::save_latch(&env, latch_id, &latch);
        let head = Self::append_receipt(
            &env,
            latch_id,
            ReceiptKind::Dispute,
            Some(milestone_index),
            None,
            evidence_hash.clone(),
        );
        DisputeRaised {
            latch_id,
            milestone_index,
            raised_by: caller,
            evidence_hash,
            receipt_hash: head.clone(),
        }
        .publish(&env);
        Ok(head)
    }

    /// The named arbiter settles a disputed milestone, splitting its amount
    /// `worker_bps` basis points to the worker and the remainder to the
    /// funder. The split and ruling hash are bound into the receipt chain.
    /// Returns `(worker_amount, funder_amount)`, which always sum to the
    /// milestone amount exactly.
    pub fn resolve_dispute(
        env: Env,
        arbiter: Address,
        latch_id: u64,
        milestone_index: u32,
        worker_bps: u32,
        ruling_hash: BytesN<32>,
    ) -> Result<(i128, i128), Error> {
        let latch = Self::load_latch(&env, latch_id)?;
        let named = latch.arbiter.as_ref().ok_or(Error::NoArbiter)?;
        if &arbiter != named {
            return Err(Error::NotArbiter);
        }
        arbiter.require_auth();
        if worker_bps > 10_000 {
            return Err(Error::InvalidBps);
        }
        Self::settle(env, latch_id, latch, milestone_index, Some((worker_bps, ruling_hash)))
    }

    /// Anyone may execute the fixed split at or after the seven-day cutoff.
    /// Neither the destination nor the share is supplied by the caller.
    pub fn timeout_dispute(
        env: Env,
        latch_id: u64,
        milestone_index: u32,
    ) -> Result<(i128, i128), Error> {
        let latch = Self::load_latch(&env, latch_id)?;
        Self::settle(env, latch_id, latch, milestone_index, None)
    }

    fn settle(
        env: Env,
        latch_id: u64,
        mut latch: Latch,
        milestone_index: u32,
        ruling: Option<(u32, BytesN<32>)>,
    ) -> Result<(i128, i128), Error> {
        let mut milestone = Self::milestone(&latch, milestone_index)?;
        if milestone.status.is_final() {
            return Err(Error::AlreadyFinal);
        }
        if milestone.status != MilestoneStatus::Disputed {
            return Err(Error::NotDisputed);
        }
        let cutoff = milestone.resolve_by.ok_or(Error::NotDisputed)?;
        let timed_out = env.ledger().timestamp() >= cutoff;
        let (worker_bps, ruling_hash, kind) = match (timed_out, ruling) {
            (false, Some((bps, hash))) => (bps, hash, ReceiptKind::Resolution),
            (true, None) => (
                DEFAULT_WORKER_BPS,
                env.crypto().sha256(&Bytes::from_slice(&env, b"LedgerLatch/timeout/v1")).into(),
                ReceiptKind::Timeout,
            ),
            (true, Some(_)) => return Err(Error::RefereeWindowClosed),
            (false, None) => return Err(Error::RefereeWindowOpen),
        };
        // floor(amount * bps / 10000) without overflowing on large amounts:
        // split amount into whole 10000s and a remainder first.
        let amount = milestone.amount;
        let bps = worker_bps as i128;
        let worker_amount = (amount / 10_000)
            .checked_mul(bps)
            .and_then(|q| {
                ((amount % 10_000) * bps / 10_000)
                    .checked_add(q)
            })
            .ok_or(Error::Overflow)?;
        let funder_amount = amount - worker_amount;

        milestone.status = MilestoneStatus::Resolved;
        latch.milestones.set(milestone_index, milestone);
        Self::save_latch(&env, latch_id, &latch);
        let token_client = token::Client::new(&env, &latch.token);
        let contract = env.current_contract_address();
        if worker_amount > 0 {
            token_client.transfer(&contract, &latch.worker, &worker_amount);
        }
        if funder_amount > 0 {
            token_client.transfer(&contract, &latch.funder, &funder_amount);
        }
        let head = Self::append_receipt(
            &env,
            latch_id,
            kind,
            Some(milestone_index),
            Some(worker_bps),
            ruling_hash,
        );
        DisputeResolved {
            latch_id,
            milestone_index,
            worker_bps,
            worker_amount,
            funder_amount,
            timed_out,
            receipt_hash: head,
        }
        .publish(&env);
        Ok((worker_amount, funder_amount))
    }

    /// Permissionlessly extend a latch entry's storage TTL (~30 days), so a
    /// long-running latch is not archived before settlement. Anyone may pay
    /// for this; it changes no state.
    pub fn bump_latch(env: Env, latch_id: u64) -> Result<(), Error> {
        Self::load_latch(&env, latch_id)?;
        env.storage().persistent().extend_ttl(
            &DataKey::Latch(latch_id),
            TTL_EXTEND_TO,
            TTL_EXTEND_TO,
        );
        env.storage()
            .instance()
            .extend_ttl(TTL_EXTEND_TO, TTL_EXTEND_TO);
        Ok(())
    }

    /// Permissionlessly extend a receipt entry's storage TTL (~30 days), so
    /// the chain stays verifiable. Anyone may pay for this.
    pub fn bump_receipt(env: Env, index: u64) -> Result<(), Error> {
        if env
            .storage()
            .persistent()
            .get::<_, Receipt>(&DataKey::Receipt(index))
            .is_none()
        {
            return Err(Error::ReceiptNotFound);
        }
        env.storage().persistent().extend_ttl(
            &DataKey::Receipt(index),
            TTL_EXTEND_TO,
            TTL_EXTEND_TO,
        );
        env.storage()
            .instance()
            .extend_ttl(TTL_EXTEND_TO, TTL_EXTEND_TO);
        Ok(())
    }

    // ---- Views (used by the verifier UI) ----

    pub fn get_latch(env: Env, latch_id: u64) -> Option<Latch> {
        env.storage().persistent().get(&DataKey::Latch(latch_id))
    }

    pub fn latch_count(env: Env) -> u64 {
        env.storage()
            .instance()
            .get(&DataKey::LatchCount)
            .unwrap_or(0)
    }

    pub fn get_receipt(env: Env, index: u64) -> Option<Receipt> {
        env.storage().persistent().get(&DataKey::Receipt(index))
    }

    pub fn receipt_count(env: Env) -> u64 {
        env.storage()
            .instance()
            .get(&DataKey::ReceiptCount)
            .unwrap_or(0)
    }

    /// Hash of the latest receipt, or 32 zero bytes if the chain is empty.
    pub fn head_hash(env: Env) -> BytesN<32> {
        env.storage()
            .instance()
            .get(&DataKey::HeadHash)
            .unwrap_or(BytesN::from_array(&env, &[0u8; 32]))
    }

    // ---- Internals ----

    fn load_latch(env: &Env, latch_id: u64) -> Result<Latch, Error> {
        env.storage()
            .persistent()
            .get(&DataKey::Latch(latch_id))
            .ok_or(Error::LatchNotFound)
    }

    fn save_latch(env: &Env, latch_id: u64, latch: &Latch) {
        let key = DataKey::Latch(latch_id);
        env.storage().persistent().set(&key, latch);
        env.storage()
            .persistent()
            .extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
        // Counters/head live in instance storage; keep them alive as long
        // as the latches they index, or ids could be reused after expiry.
        env.storage()
            .instance()
            .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
    }

    fn milestone(latch: &Latch, milestone_index: u32) -> Result<Milestone, Error> {
        latch
            .milestones
            .get(milestone_index)
            .ok_or(Error::MilestoneNotFound)
    }

    fn require_worker(latch: &Latch, worker: &Address) -> Result<(), Error> {
        if *worker != latch.worker {
            return Err(Error::NotWorker);
        }
        Ok(())
    }

    /// Append a receipt to the global chain and return its hash.
    /// receipt_hash = SHA-256(prev_hash || latch_id_be64 || kind_byte
    ///     || milestone_index_be32_or_FFFFFFFF || worker_bps_be32_or_FFFFFFFF
    ///     || hash || timestamp_be64)
    fn append_receipt(
        env: &Env,
        latch_id: u64,
        kind: ReceiptKind,
        milestone_index: Option<u32>,
        worker_bps: Option<u32>,
        hash: BytesN<32>,
    ) -> BytesN<32> {
        let index = Self::receipt_count(env.clone());
        let prev_hash = Self::head_hash(env.clone());
        let timestamp = env.ledger().timestamp();

        let mut preimage = Bytes::new(env);
        preimage.append(&Bytes::from_slice(env, &prev_hash.to_array()));
        preimage.append(&Bytes::from_slice(env, &latch_id.to_be_bytes()));
        preimage.push_back(match kind {
            ReceiptKind::Checkpoint => 0u8,
            ReceiptKind::Proof => 1u8,
            ReceiptKind::Dispute => 2u8,
            ReceiptKind::Resolution => 3u8,
            ReceiptKind::Timeout => 4u8,
        });
        preimage.append(&Bytes::from_slice(
            env,
            &milestone_index.unwrap_or(u32::MAX).to_be_bytes(),
        ));
        preimage.append(&Bytes::from_slice(
            env,
            &worker_bps.unwrap_or(u32::MAX).to_be_bytes(),
        ));
        preimage.append(&Bytes::from_slice(env, &hash.to_array()));
        preimage.append(&Bytes::from_slice(env, &timestamp.to_be_bytes()));
        let receipt_hash: BytesN<32> = env.crypto().sha256(&preimage).into();

        let receipt = Receipt {
            index,
            latch_id,
            kind,
            milestone_index,
            worker_bps,
            hash,
            prev_hash,
            receipt_hash: receipt_hash.clone(),
            timestamp,
        };
        let key = DataKey::Receipt(index);
        env.storage().persistent().set(&key, &receipt);
        env.storage()
            .persistent()
            .extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
        env.storage()
            .instance()
            .set(&DataKey::ReceiptCount, &(index + 1));
        env.storage()
            .instance()
            .set(&DataKey::HeadHash, &receipt_hash);
        env.storage()
            .instance()
            .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
        receipt_hash
    }
}

#[cfg(test)]
mod test;
