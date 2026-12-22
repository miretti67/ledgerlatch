//! LedgerLatch — milestone escrow for agent/human freelance work on Stellar.
//!
//! A funder locks a token amount into a "latch" naming a worker, a
//! proof-hash commitment (SHA-256 of the agreed deliverable) and a deadline.
//! The worker records progress as checkpoint receipts and finally submits the
//! deliverable hash. Every receipt is appended to a single global,
//! append-only chain where each receipt hashes the previous one, so the work
//! history cannot be quietly rewritten or reordered.
//!
//! - Matching proof  -> latch becomes `Proven`; anyone may call `release`
//!   (the proof check is objective, so the funder cannot hold the worker
//!   hostage by refusing to click) and the escrow pays the worker.
//! - No matching proof by the deadline -> anyone may call `refund` and the
//!   escrow returns to the funder. The deadline is inclusive for the worker:
//!   a proof at `timestamp == deadline` counts, and refund only opens after.
//! - A proven latch can never be refunded; a released/refunded latch is final.
//!
//! Assumptions (see README "Design notes"): the token must be a standard
//! Stellar Asset Contract / SEP-41 token whose `transfer` moves exactly the
//! stated amount — fee-on-transfer or rebasing tokens can underfund an
//! escrow and are unsupported. Storage TTLs are extended ~30 days on every
//! write; a latch/receipt left untouched longer than that may be archived
//! and need a TTL bump/restore before it can be read or settled.

#![no_std]

use soroban_sdk::{
    contract, contracterror, contractevent, contractimpl, contracttype, token, Address, Bytes,
    BytesN, Env,
};

/// ~30 days of ledgers (5s/ledger), used for storage TTL extension.
const TTL_THRESHOLD: u32 = 100_000;
const TTL_EXTEND_TO: u32 = 518_400;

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
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Status {
    /// Funded, waiting for a matching proof.
    Open,
    /// Matching proof recorded in the receipt chain; releasable.
    Proven,
    /// Paid out to the worker. Final.
    Released,
    /// Returned to the funder after the deadline. Final.
    Refunded,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ReceiptKind {
    /// Progress checkpoint hash recorded by the worker (does not unlock).
    Checkpoint,
    /// Deliverable hash matching the latch commitment (unlocks release).
    Proof,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Latch {
    pub funder: Address,
    pub worker: Address,
    pub token: Address,
    pub amount: i128,
    /// SHA-256 of the agreed deliverable, committed at creation.
    pub proof_commitment: BytesN<32>,
    /// Ledger timestamp (seconds) by which proof must be submitted.
    pub deadline: u64,
    pub status: Status,
    pub created_at: u64,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Receipt {
    pub index: u64,
    pub latch_id: u64,
    pub kind: ReceiptKind,
    /// The hash the worker submitted (checkpoint or deliverable hash).
    pub hash: BytesN<32>,
    /// `receipt_hash` of the previous receipt (32 zero bytes for genesis).
    pub prev_hash: BytesN<32>,
    /// SHA-256(prev_hash || latch_id_be || kind_byte || hash || timestamp_be).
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
    pub amount: i128,
    pub deadline: u64,
}

#[contractevent]
pub struct Proven {
    #[topic]
    pub latch_id: u64,
    pub receipt_hash: BytesN<32>,
}

#[contractevent]
pub struct Released {
    #[topic]
    pub latch_id: u64,
    pub worker: Address,
    pub amount: i128,
}

#[contractevent]
pub struct Refunded {
    #[topic]
    pub latch_id: u64,
    pub funder: Address,
    pub amount: i128,
}

#[contract]
pub struct LedgerLatch;

#[contractimpl]
impl LedgerLatch {
    /// Create a latch and lock `amount` of `token` from `funder` in escrow.
    /// Returns the latch id.
    pub fn create_latch(
        env: Env,
        funder: Address,
        worker: Address,
        token: Address,
        amount: i128,
        proof_commitment: BytesN<32>,
        deadline: u64,
    ) -> Result<u64, Error> {
        funder.require_auth();
        if amount <= 0 {
            return Err(Error::InvalidAmount);
        }
        let now = env.ledger().timestamp();
        if deadline <= now {
            return Err(Error::InvalidDeadline);
        }

        // Lock the funds first; if the transfer fails nothing is recorded.
        token::Client::new(&env, &token).transfer(
            &funder,
            &env.current_contract_address(),
            &amount,
        );

        let id = Self::latch_count(env.clone());
        let latch = Latch {
            funder: funder.clone(),
            worker,
            token,
            amount,
            proof_commitment,
            deadline,
            status: Status::Open,
            created_at: now,
        };
        Self::save_latch(&env, id, &latch);
        env.storage().instance().set(&DataKey::LatchCount, &(id + 1));
        Created {
            latch_id: id,
            funder,
            amount,
            deadline,
        }
        .publish(&env);
        Ok(id)
    }

    /// Worker records a progress checkpoint hash in the receipt chain.
    /// Checkpoints build the tamper-evident work history; they do not unlock
    /// payment. Returns the new receipt hash (the chain head).
    pub fn submit_checkpoint(
        env: Env,
        worker: Address,
        latch_id: u64,
        checkpoint_hash: BytesN<32>,
    ) -> Result<BytesN<32>, Error> {
        let latch = Self::load_latch(&env, latch_id)?;
        Self::require_worker(&latch, &worker)?;
        worker.require_auth();
        match latch.status {
            Status::Open => {}
            Status::Proven => return Err(Error::ProofAlreadySubmitted),
            Status::Released | Status::Refunded => return Err(Error::AlreadyFinal),
        }
        if env.ledger().timestamp() > latch.deadline {
            return Err(Error::DeadlinePassed);
        }
        Ok(Self::append_receipt(
            &env,
            latch_id,
            ReceiptKind::Checkpoint,
            checkpoint_hash,
        ))
    }

    /// Worker submits the deliverable hash. It must equal the commitment made
    /// at creation; a wrong hash is rejected and nothing is recorded. On a
    /// match the proof is chained into the receipt log and the latch becomes
    /// `Proven`. Returns the new receipt hash (the chain head).
    pub fn submit_proof(
        env: Env,
        worker: Address,
        latch_id: u64,
        proof_hash: BytesN<32>,
    ) -> Result<BytesN<32>, Error> {
        let mut latch = Self::load_latch(&env, latch_id)?;
        Self::require_worker(&latch, &worker)?;
        worker.require_auth();
        match latch.status {
            Status::Open => {}
            Status::Proven => return Err(Error::ProofAlreadySubmitted),
            Status::Released | Status::Refunded => return Err(Error::AlreadyFinal),
        }
        if env.ledger().timestamp() > latch.deadline {
            return Err(Error::DeadlinePassed);
        }
        if proof_hash != latch.proof_commitment {
            return Err(Error::WrongProof);
        }

        let head = Self::append_receipt(&env, latch_id, ReceiptKind::Proof, proof_hash);
        latch.status = Status::Proven;
        Self::save_latch(&env, latch_id, &latch);
        Proven {
            latch_id,
            receipt_hash: head.clone(),
        }
        .publish(&env);
        Ok(head)
    }

    /// Pay the escrow to the worker. Only possible once a matching proof is
    /// in the chain. Permissionless by design: the proof check is objective,
    /// so neither party can block a payout that has been earned.
    pub fn release(env: Env, latch_id: u64) -> Result<(), Error> {
        let mut latch = Self::load_latch(&env, latch_id)?;
        match latch.status {
            Status::Proven => {}
            Status::Open => return Err(Error::NotProven),
            Status::Released | Status::Refunded => return Err(Error::AlreadyFinal),
        }
        // Mark final before paying out (checks-effects-interactions).
        latch.status = Status::Released;
        Self::save_latch(&env, latch_id, &latch);
        token::Client::new(&env, &latch.token).transfer(
            &env.current_contract_address(),
            &latch.worker,
            &latch.amount,
        );
        Released {
            latch_id,
            worker: latch.worker.clone(),
            amount: latch.amount,
        }
        .publish(&env);
        Ok(())
    }

    /// Return the escrow to the funder. Only possible after the deadline and
    /// only if no matching proof was submitted. Permissionless: the outcome
    /// is fully determined by on-chain state.
    pub fn refund(env: Env, latch_id: u64) -> Result<(), Error> {
        let mut latch = Self::load_latch(&env, latch_id)?;
        match latch.status {
            Status::Open => {}
            Status::Proven => return Err(Error::ProofAlreadySubmitted),
            Status::Released | Status::Refunded => return Err(Error::AlreadyFinal),
        }
        if env.ledger().timestamp() <= latch.deadline {
            return Err(Error::DeadlineNotReached);
        }
        latch.status = Status::Refunded;
        Self::save_latch(&env, latch_id, &latch);
        token::Client::new(&env, &latch.token).transfer(
            &env.current_contract_address(),
            &latch.funder,
            &latch.amount,
        );
        Refunded {
            latch_id,
            funder: latch.funder.clone(),
            amount: latch.amount,
        }
        .publish(&env);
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

    fn require_worker(latch: &Latch, worker: &Address) -> Result<(), Error> {
        if *worker != latch.worker {
            return Err(Error::NotWorker);
        }
        Ok(())
    }

    /// Append a receipt to the global chain and return its hash.
    /// receipt_hash = SHA-256(prev_hash || latch_id_be64 || kind_byte
    ///                        || hash || timestamp_be64)
    fn append_receipt(
        env: &Env,
        latch_id: u64,
        kind: ReceiptKind,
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
        });
        preimage.append(&Bytes::from_slice(env, &hash.to_array()));
        preimage.append(&Bytes::from_slice(env, &timestamp.to_be_bytes()));
        let receipt_hash: BytesN<32> = env.crypto().sha256(&preimage).into();

        let receipt = Receipt {
            index,
            latch_id,
            kind,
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
