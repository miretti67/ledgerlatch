use super::*;
use soroban_sdk::{
    contract, contractimpl, contracttype,
    testutils::{Address as _, Ledger as _},
    token, vec, Address, Bytes, BytesN, Env, Vec,
};

const START: u64 = 1_700_000_000;
const AMOUNT: i128 = 100_000_000; // 10 units at 7 decimals

struct Setup {
    env: Env,
    client: LedgerLatchClient<'static>,
    token: Address,
    funder: Address,
    worker: Address,
}

fn setup() -> Setup {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().set_timestamp(START);

    let funder = Address::generate(&env);
    let worker = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let sac = env.register_stellar_asset_contract_v2(token_admin);
    let token = sac.address();
    token::StellarAssetClient::new(&env, &token).mint(&funder, &(AMOUNT * 10));

    let contract_id = env.register(LedgerLatch, ());
    let client = LedgerLatchClient::new(&env, &contract_id);
    Setup {
        env,
        client,
        token,
        funder,
        worker,
    }
}

fn hash_of(env: &Env, data: &[u8]) -> BytesN<32> {
    env.crypto()
        .sha256(&Bytes::from_slice(env, data))
        .into()
}

fn commit(env: &Env, inner: &BytesN<32>) -> BytesN<32> {
    hash_of(env, &inner.to_array())
}

fn balance(s: &Setup, who: &Address) -> i128 {
    token::Client::new(&s.env, &s.token).balance(who)
}

fn create(s: &Setup, inner: &BytesN<32>, deadline: u64) -> u64 {
    s.client.create_latch(
        &s.funder,
        &s.worker,
        &s.token,
        &AMOUNT,
        &commit(&s.env, inner),
        &deadline,
        &None,
    )
}

fn create_with_arbiter(
    s: &Setup,
    inner: &BytesN<32>,
    deadline: u64,
    arbiter: &Address,
) -> u64 {
    s.client.create_latch(
        &s.funder,
        &s.worker,
        &s.token,
        &AMOUNT,
        &commit(&s.env, inner),
        &deadline,
        &Some(arbiter.clone()),
    )
}

fn spec(env: &Env, amount: i128, inner: BytesN<32>, deadline: u64) -> MilestoneSpec {
    MilestoneSpec {
        amount,
        proof_commitment: commit(env, &inner),
        deadline,
    }
}

fn mstatus(s: &Setup, latch_id: u64, index: u32) -> MilestoneStatus {
    s.client
        .get_latch(&latch_id)
        .unwrap()
        .milestones
        .get(index)
        .unwrap()
        .status
}

/// Independently recompute a receipt hash from its preimage spec:
/// SHA-256(prev || latch_id_be64 || kind_byte || milestone_be32_or_FFFFFFFF
///         || bps_be32_or_FFFFFFFF || hash || ts_be64).
fn recompute(env: &Env, r: &Receipt) -> BytesN<32> {
    recompute_with_bps(env, r, r.worker_bps)
}

fn recompute_with_bps(env: &Env, r: &Receipt, bps: Option<u32>) -> BytesN<32> {
    let mut preimage = Bytes::new(env);
    preimage.append(&Bytes::from_slice(env, &r.prev_hash.to_array()));
    preimage.append(&Bytes::from_slice(env, &r.latch_id.to_be_bytes()));
    preimage.push_back(match r.kind {
        ReceiptKind::Checkpoint => 0u8,
        ReceiptKind::Proof => 1u8,
        ReceiptKind::Dispute => 2u8,
        ReceiptKind::Resolution => 3u8,
        ReceiptKind::Timeout => 4u8,
    });
    preimage.append(&Bytes::from_slice(
        env,
        &r.milestone_index.unwrap_or(u32::MAX).to_be_bytes(),
    ));
    preimage.append(&Bytes::from_slice(
        env,
        &bps.unwrap_or(u32::MAX).to_be_bytes(),
    ));
    preimage.append(&Bytes::from_slice(env, &r.hash.to_array()));
    preimage.append(&Bytes::from_slice(env, &r.timestamp.to_be_bytes()));
    env.crypto().sha256(&preimage).into()
}

#[test]
fn create_locks_funds_and_stores_latch() {
    let s = setup();
    let inner = hash_of(&s.env, b"final deliverable v1");
    let id = create(&s, &inner, START + 3600);

    assert_eq!(id, 0);
    assert_eq!(s.client.latch_count(), 1);
    assert_eq!(balance(&s, &s.funder), AMOUNT * 10 - AMOUNT);
    assert_eq!(balance(&s, &s.client.address), AMOUNT);

    let latch = s.client.get_latch(&id).unwrap();
    assert_eq!(latch.funder, s.funder);
    assert_eq!(latch.worker, s.worker);
    assert_eq!(latch.token, s.token);
    assert_eq!(latch.arbiter, None);
    assert_eq!(latch.checkpoint_count, 0);
    assert_eq!(latch.created_at, START);
    assert_eq!(latch.milestones.len(), 1);
    let m = latch.milestones.get(0).unwrap();
    assert_eq!(m.amount, AMOUNT);
    assert_eq!(m.proof_commitment, commit(&s.env, &inner));
    assert_eq!(m.deadline, START + 3600);
    assert_eq!(m.status, MilestoneStatus::Open);
}

#[test]
fn happy_path_prove_then_release_pays_worker() {
    let s = setup();
    let inner = hash_of(&s.env, b"final deliverable v1");
    let id = create(&s, &inner, START + 3600);

    let head = s.client.submit_proof(&s.worker, &id, &0, &inner);
    assert_eq!(mstatus(&s, id, 0), MilestoneStatus::Proven);
    assert_eq!(s.client.head_hash(), head);
    assert_eq!(s.client.receipt_count(), 1);

    assert_eq!(s.client.release(&id), AMOUNT);
    assert_eq!(mstatus(&s, id, 0), MilestoneStatus::Released);
    assert_eq!(balance(&s, &s.worker), AMOUNT);
    assert_eq!(balance(&s, &s.client.address), 0);
}

#[test]
fn public_commitment_is_not_a_valid_reveal() {
    let s = setup();
    let inner = hash_of(&s.env, b"unpublished draft");
    let id = create(&s, &inner, START + 60);
    let copied = s.client.get_latch(&id).unwrap().milestones.get(0).unwrap().proof_commitment;
    let head = s.client.head_hash();
    assert_eq!(
        s.client.try_submit_proof(&s.worker, &id, &0, &copied),
        Err(Ok(Error::WrongProof))
    );
    assert_eq!(s.client.receipt_count(), 0);
    assert_eq!(s.client.head_hash(), head);
    assert_eq!(mstatus(&s, id, 0), MilestoneStatus::Open);
    assert_eq!(s.client.try_release(&id), Err(Ok(Error::NotProven)));
    assert_eq!(balance(&s, &s.client.address), AMOUNT);
    s.env.ledger().set_timestamp(START + 61);
    assert_eq!(s.client.refund(&id), AMOUNT);
}

#[test]
fn reveal_matches_binary_vector_and_receipt_records_inner_digest() {
    let s = setup();
    // Independent SHA-256 test vector over binary bytes, including NUL.
    let inner = hash_of(&s.env, &[0, 255, 128, 1]);
    let outer = BytesN::from_array(&s.env, &[244, 246, 51, 202, 157, 228, 206, 77, 167, 239, 11, 56, 139, 249, 214, 250, 248, 78, 146, 109, 160, 82, 124, 72, 10, 139, 27, 72, 205, 4, 72, 189]);
    let id = s.client.create_latch(
        &s.funder, &s.worker, &s.token, &AMOUNT, &outer, &(START + 60), &None,
    );
    s.client.submit_proof(&s.worker, &id, &0, &inner);
    let receipt = s.client.get_receipt(&0).unwrap();
    assert_eq!(receipt.hash, inner);
    assert_ne!(receipt.hash, outer);
    assert_eq!(commit(&s.env, &receipt.hash), outer);
    assert_eq!(s.client.release(&id), AMOUNT);
}

#[test]
fn wrong_hash_is_rejected_and_records_nothing() {
    let s = setup();
    let inner = hash_of(&s.env, b"final deliverable v1");
    let id = create(&s, &inner, START + 3600);

    let wrong = hash_of(&s.env, b"some other file");
    let res = s.client.try_submit_proof(&s.worker, &id, &0, &wrong);
    assert_eq!(res, Err(Ok(Error::WrongProof)));
    assert_eq!(s.client.receipt_count(), 0);
    assert_eq!(mstatus(&s, id, 0), MilestoneStatus::Open);
    // Still locked: release must fail too.
    assert_eq!(s.client.try_release(&id), Err(Ok(Error::NotProven)));
}

#[test]
fn double_release_is_rejected() {
    let s = setup();
    let inner = hash_of(&s.env, b"deliverable");
    let id = create(&s, &inner, START + 3600);
    s.client.submit_proof(&s.worker, &id, &0, &inner);
    s.client.release(&id);

    assert_eq!(s.client.try_release(&id), Err(Ok(Error::AlreadyFinal)));
    assert_eq!(s.client.try_refund(&id), Err(Ok(Error::AlreadyFinal)));
    assert_eq!(balance(&s, &s.worker), AMOUNT); // paid exactly once
}

#[test]
fn refund_after_deadline_without_proof() {
    let s = setup();
    let inner = hash_of(&s.env, b"never delivered");
    let id = create(&s, &inner, START + 3600);

    // Too early.
    assert_eq!(
        s.client.try_refund(&id),
        Err(Ok(Error::DeadlineNotReached))
    );

    s.env.ledger().set_timestamp(START + 3601);
    // Late proof no longer counts.
    assert_eq!(
        s.client.try_submit_proof(&s.worker, &id, &0, &inner),
        Err(Ok(Error::DeadlinePassed))
    );

    assert_eq!(s.client.refund(&id), AMOUNT);
    assert_eq!(mstatus(&s, id, 0), MilestoneStatus::Refunded);
    assert_eq!(balance(&s, &s.funder), AMOUNT * 10);
    assert_eq!(balance(&s, &s.client.address), 0);
    // Double refund rejected.
    assert_eq!(s.client.try_refund(&id), Err(Ok(Error::AlreadyFinal)));
}

#[test]
fn proven_latch_cannot_be_refunded() {
    let s = setup();
    let inner = hash_of(&s.env, b"deliverable");
    let id = create(&s, &inner, START + 3600);
    s.client.submit_proof(&s.worker, &id, &0, &inner);

    s.env.ledger().set_timestamp(START + 7200); // past deadline
    assert_eq!(
        s.client.try_refund(&id),
        Err(Ok(Error::ProofAlreadySubmitted))
    );
    // But release still works after the deadline once proven.
    s.client.release(&id);
    assert_eq!(balance(&s, &s.worker), AMOUNT);
}

#[test]
fn receipt_chain_links_and_recomputes() {
    let s = setup();
    let inner = hash_of(&s.env, b"final deliverable v1");
    let id = create(&s, &inner, START + 3600);

    let cp1 = hash_of(&s.env, b"checkpoint: draft");
    let cp2 = hash_of(&s.env, b"checkpoint: revision");
    s.client.submit_checkpoint(&s.worker, &id, &cp1);
    s.env.ledger().set_timestamp(START + 60);
    s.client.submit_checkpoint(&s.worker, &id, &cp2);
    s.env.ledger().set_timestamp(START + 120);
    let head = s.client.submit_proof(&s.worker, &id, &0, &inner);

    assert_eq!(s.client.receipt_count(), 3);
    assert_eq!(s.client.head_hash(), head);

    let r0 = s.client.get_receipt(&0).unwrap();
    let r1 = s.client.get_receipt(&1).unwrap();
    let r2 = s.client.get_receipt(&2).unwrap();

    // Genesis links to zero hash; each next receipt links to the previous.
    assert_eq!(r0.prev_hash, BytesN::from_array(&s.env, &[0u8; 32]));
    assert_eq!(r1.prev_hash, r0.receipt_hash);
    assert_eq!(r2.prev_hash, r1.receipt_hash);
    assert_eq!(r2.receipt_hash, head);
    assert_eq!(r0.kind, ReceiptKind::Checkpoint);
    assert_eq!(r0.milestone_index, None);
    assert_eq!(r2.kind, ReceiptKind::Proof);
    assert_eq!(r2.milestone_index, Some(0));
    assert_eq!(r2.worker_bps, None);
    assert_eq!(r2.hash, inner);

    for r in [&r0, &r1, &r2] {
        assert_eq!(recompute(&s.env, r), r.receipt_hash);
    }
}

#[test]
fn checkpoint_alone_does_not_unlock_release() {
    let s = setup();
    let inner = hash_of(&s.env, b"deliverable");
    let id = create(&s, &inner, START + 3600);
    s.client
        .submit_checkpoint(&s.worker, &id, &hash_of(&s.env, b"wip"));
    assert_eq!(s.client.try_release(&id), Err(Ok(Error::NotProven)));
    assert_eq!(s.client.get_latch(&id).unwrap().checkpoint_count, 1);
}

#[test]
fn only_named_worker_can_submit() {
    let s = setup();
    let inner = hash_of(&s.env, b"deliverable");
    let id = create(&s, &inner, START + 3600);
    let impostor = Address::generate(&s.env);
    assert_eq!(
        s.client.try_submit_proof(&impostor, &id, &0, &inner),
        Err(Ok(Error::NotWorker))
    );
    assert_eq!(
        s.client
            .try_submit_checkpoint(&impostor, &id, &inner),
        Err(Ok(Error::NotWorker))
    );
}

#[test]
fn invalid_create_params_rejected() {
    let s = setup();
    let inner = hash_of(&s.env, b"deliverable");
    assert_eq!(
        s.client.try_create_latch(
            &s.funder,
            &s.worker,
            &s.token,
            &0,
            &commit(&s.env, &inner),
            &(START + 3600),
            &None
        ),
        Err(Ok(Error::InvalidAmount))
    );
    assert_eq!(
        s.client.try_create_latch(
            &s.funder,
            &s.worker,
            &s.token,
            &AMOUNT,
            &inner,
            &START, // deadline not in the future
            &None
        ),
        Err(Ok(Error::InvalidDeadline))
    );
    assert_eq!(s.client.latch_count(), 0);
}

#[test]
fn deadline_boundary_is_inclusive_for_proof() {
    let s = setup();
    let inner = hash_of(&s.env, b"deliverable");
    let id = create(&s, &inner, START + 3600);

    // Exactly at the deadline: refund is not yet open, proof still counts.
    s.env.ledger().set_timestamp(START + 3600);
    assert_eq!(
        s.client.try_refund(&id),
        Err(Ok(Error::DeadlineNotReached))
    );
    s.client.submit_proof(&s.worker, &id, &0, &inner);
    assert_eq!(mstatus(&s, id, 0), MilestoneStatus::Proven);
}

#[test]
fn unknown_latch_rejected() {
    let s = setup();
    assert_eq!(s.client.try_release(&99), Err(Ok(Error::LatchNotFound)));
    assert_eq!(s.client.try_refund(&99), Err(Ok(Error::LatchNotFound)));
    assert!(s.client.get_latch(&99).is_none());
}

#[test]
fn authorization_is_actually_required() {
    // setup() mocks all auths; clear them to prove require_auth bites.
    // Auth failure is a host error, not a contract Error variant.
    let s = setup();
    let inner = hash_of(&s.env, b"deliverable");
    s.env.mock_auths(&[]);
    let res = s.client.try_create_latch(
        &s.funder,
        &s.worker,
        &s.token,
        &AMOUNT,
        &commit(&s.env, &inner),
        &(START + 3600),
        &None,
    );
    assert!(res.is_err(), "unauthenticated create must fail: {res:?}");
    assert_eq!(s.client.latch_count(), 0);

    // Positive control + unauthenticated proof submission.
    s.env.mock_all_auths();
    let id = create(&s, &inner, START + 3600);
    s.env.mock_auths(&[]);
    let res = s.client.try_submit_proof(&s.worker, &id, &0, &inner);
    assert!(res.is_err(), "unauthenticated proof must fail: {res:?}");
    assert_eq!(s.client.receipt_count(), 0);
    assert_eq!(mstatus(&s, id, 0), MilestoneStatus::Open);
}

#[test]
fn failed_funding_leaves_no_partial_latch() {
    let s = setup();
    let inner = hash_of(&s.env, b"deliverable");
    let broke = Address::generate(&s.env); // zero balance
    let res = s.client.try_create_latch(
        &broke,
        &s.worker,
        &s.token,
        &AMOUNT,
        &commit(&s.env, &inner),
        &(START + 3600),
        &None,
    );
    assert!(res.is_err());
    assert_eq!(s.client.latch_count(), 0);
    assert!(s.client.get_latch(&0).is_none());
    assert_eq!(balance(&s, &s.client.address), 0);
}

#[test]
fn receipt_chain_is_global_across_latches() {
    let s = setup();
    let c_a = hash_of(&s.env, b"deliverable a");
    let c_b = hash_of(&s.env, b"deliverable b");
    let a = create(&s, &c_a, START + 3600);
    let b = create(&s, &c_b, START + 3600);
    assert_eq!((a, b), (0, 1));
    // Escrows are pooled in one balance but tracked per latch.
    assert_eq!(balance(&s, &s.client.address), AMOUNT * 2);

    s.client
        .submit_checkpoint(&s.worker, &a, &hash_of(&s.env, b"a wip"));
    let head = s.client.submit_proof(&s.worker, &b, &0, &c_b);

    let r0 = s.client.get_receipt(&0).unwrap();
    let r1 = s.client.get_receipt(&1).unwrap();
    assert_eq!((r0.index, r0.latch_id), (0, a));
    assert_eq!((r1.index, r1.latch_id), (1, b));
    assert_eq!(r1.prev_hash, r0.receipt_hash);
    assert_eq!(s.client.head_hash(), head);
    assert_eq!(head, r1.receipt_hash);

    // Settling b pays exactly one AMOUNT and leaves a's escrow intact.
    s.client.release(&b);
    assert_eq!(balance(&s, &s.worker), AMOUNT);
    assert_eq!(balance(&s, &s.client.address), AMOUNT);
    assert_eq!(mstatus(&s, a, 0), MilestoneStatus::Open);
}

#[test]
fn second_proof_and_post_final_work_are_rejected() {
    let s = setup();
    let inner = hash_of(&s.env, b"deliverable");
    let id = create(&s, &inner, START + 3600);
    let head = s.client.submit_proof(&s.worker, &id, &0, &inner);

    // Duplicate proof rejected; no open milestone left for checkpoints.
    assert_eq!(
        s.client.try_submit_proof(&s.worker, &id, &0, &inner),
        Err(Ok(Error::ProofAlreadySubmitted))
    );
    assert_eq!(
        s.client
            .try_submit_checkpoint(&s.worker, &id, &hash_of(&s.env, b"late")),
        Err(Ok(Error::NoOpenMilestone))
    );
    assert_eq!(s.client.receipt_count(), 1);
    assert_eq!(s.client.head_hash(), head);

    // After release, the receipt log is closed for this latch.
    s.client.release(&id);
    assert_eq!(
        s.client.try_submit_proof(&s.worker, &id, &0, &inner),
        Err(Ok(Error::AlreadyFinal))
    );
    assert_eq!(
        s.client
            .try_submit_checkpoint(&s.worker, &id, &hash_of(&s.env, b"late")),
        Err(Ok(Error::AlreadyFinal))
    );
    assert_eq!(s.client.receipt_count(), 1);
    assert_eq!(balance(&s, &s.worker), AMOUNT);
}

#[test]
fn no_work_after_refund_and_checkpoint_deadline_boundary() {
    let s = setup();
    let inner = hash_of(&s.env, b"never delivered");
    let id = create(&s, &inner, START + 3600);

    // Checkpoint exactly at the deadline counts; one second later it does not.
    s.env.ledger().set_timestamp(START + 3600);
    s.client
        .submit_checkpoint(&s.worker, &id, &hash_of(&s.env, b"last minute"));
    let r = s.client.get_receipt(&0).unwrap();
    assert_eq!(r.timestamp, START + 3600);
    assert_eq!(mstatus(&s, id, 0), MilestoneStatus::Open);

    s.env.ledger().set_timestamp(START + 3601);
    assert_eq!(
        s.client
            .try_submit_checkpoint(&s.worker, &id, &hash_of(&s.env, b"too late")),
        Err(Ok(Error::DeadlinePassed))
    );
    assert_eq!(s.client.receipt_count(), 1);

    s.client.refund(&id);
    assert_eq!(
        s.client.try_submit_proof(&s.worker, &id, &0, &inner),
        Err(Ok(Error::AlreadyFinal))
    );
    assert_eq!(
        s.client
            .try_submit_checkpoint(&s.worker, &id, &hash_of(&s.env, b"late")),
        Err(Ok(Error::AlreadyFinal))
    );
    assert_eq!(s.client.receipt_count(), 1);
    assert_eq!(balance(&s, &s.funder), AMOUNT * 10);
}

#[test]
fn empty_chain_views_and_negative_amount() {
    let s = setup();
    assert_eq!(s.client.receipt_count(), 0);
    assert_eq!(s.client.head_hash(), BytesN::from_array(&s.env, &[0u8; 32]));
    assert!(s.client.get_receipt(&0).is_none());

    let inner = hash_of(&s.env, b"deliverable");
    assert_eq!(
        s.client.try_create_latch(
            &s.funder,
            &s.worker,
            &s.token,
            &-AMOUNT,
            &commit(&s.env, &inner),
            &(START + 3600),
            &None
        ),
        Err(Ok(Error::InvalidAmount))
    );
    assert_eq!(s.client.latch_count(), 0);
}

#[test]
fn lifecycle_events_are_emitted_once_and_not_on_failure() {
    use soroban_sdk::testutils::Events as _;
    let s = setup();
    let inner = hash_of(&s.env, b"deliverable");
    // Count only this contract's events (the token SAC emits its own).
    let ours = |s: &Setup| {
        s.env
            .events()
            .all()
            .filter_by_contract(&s.client.address)
            .events()
            .len()
    };

    // events().all() reports the LAST invocation only (empty if it failed),
    // so each assertion is per-call, not cumulative.
    let id = create(&s, &inner, START + 3600);
    assert_eq!(ours(&s), 1); // Created

    // Failed calls emit nothing from this contract.
    let _ = s
        .client
        .try_submit_proof(&s.worker, &id, &0, &hash_of(&s.env, b"wrong"));
    assert_eq!(ours(&s), 0);
    let _ = s.client.try_refund(&id);
    assert_eq!(ours(&s), 0);

    s.client
        .submit_checkpoint(&s.worker, &id, &hash_of(&s.env, b"wip"));
    assert_eq!(ours(&s), 1); // Checkpoint
    s.client.submit_proof(&s.worker, &id, &0, &inner);
    assert_eq!(ours(&s), 1); // Proven
    s.client.release(&id);
    assert_eq!(ours(&s), 1); // Released
}

// ---- v2: milestones ----

#[test]
fn milestone_create_locks_total_and_stores_specs() {
    let s = setup();
    let c0 = hash_of(&s.env, b"milestone 0");
    let c1 = hash_of(&s.env, b"milestone 1");
    let arbiter = Address::generate(&s.env);
    let specs = vec![
        &s.env,
        spec(&s.env, 60_000_000, c0.clone(), START + 3600),
        spec(&s.env, 40_000_000, c1.clone(), START + 7200),
    ];
    let id = s.client.create_milestone_latch(
        &s.funder,
        &s.worker,
        &s.token,
        &specs,
        &Some(arbiter.clone()),
    );
    assert_eq!(balance(&s, &s.client.address), AMOUNT);
    let latch = s.client.get_latch(&id).unwrap();
    assert_eq!(latch.arbiter, Some(arbiter));
    assert_eq!(latch.milestones.len(), 2);
    let m0 = latch.milestones.get(0).unwrap();
    let m1 = latch.milestones.get(1).unwrap();
    assert_eq!((m0.amount, m0.deadline), (60_000_000, START + 3600));
    assert_eq!((m1.amount, m1.deadline), (40_000_000, START + 7200));
    assert_eq!(m0.proof_commitment, commit(&s.env, &c0));
    assert_eq!(m1.proof_commitment, commit(&s.env, &c1));
}

#[test]
fn invalid_milestone_specs_rejected() {
    let s = setup();
    let c = hash_of(&s.env, b"deliverable");
    let try_specs = |specs: Vec<MilestoneSpec>| {
        s.client
            .try_create_milestone_latch(&s.funder, &s.worker, &s.token, &specs, &None)
    };
    // Zero and eleven milestones.
    assert_eq!(
        try_specs(vec![&s.env]),
        Err(Ok(Error::InvalidMilestoneCount))
    );
    let mut eleven = Vec::new(&s.env);
    for i in 0..11u64 {
        eleven.push_back(spec(&s.env, 1_000_000, c.clone(), START + 3600 + i));
    }
    assert_eq!(
        try_specs(eleven),
        Err(Ok(Error::InvalidMilestoneCount))
    );
    // Non-positive amount in a later milestone.
    assert_eq!(
        try_specs(vec![
            &s.env,
            spec(&s.env, AMOUNT, c.clone(), START + 3600),
            spec(&s.env, 0, c.clone(), START + 7200),
        ]),
        Err(Ok(Error::InvalidAmount))
    );
    // Deadline not in the future in a later milestone.
    assert_eq!(
        try_specs(vec![
            &s.env,
            spec(&s.env, AMOUNT, c.clone(), START + 3600),
            spec(&s.env, AMOUNT, c.clone(), START),
        ]),
        Err(Ok(Error::InvalidDeadline))
    );
    // Decreasing deadlines.
    assert_eq!(
        try_specs(vec![
            &s.env,
            spec(&s.env, AMOUNT, c.clone(), START + 7200),
            spec(&s.env, AMOUNT, c.clone(), START + 3600),
        ]),
        Err(Ok(Error::DeadlinesNotIncreasing))
    );
    // Total overflow is caught before any transfer is attempted.
    assert_eq!(
        try_specs(vec![
            &s.env,
            spec(&s.env, i128::MAX / 2 + 1, c.clone(), START + 3600),
            spec(&s.env, i128::MAX / 2 + 1, c.clone(), START + 7200),
        ]),
        Err(Ok(Error::Overflow))
    );
    assert_eq!(s.client.latch_count(), 0);
    assert_eq!(balance(&s, &s.funder), AMOUNT * 10);
}

#[test]
fn max_milestones_accepted() {
    let s = setup();
    let c = hash_of(&s.env, b"deliverable");
    let mut specs = Vec::new(&s.env);
    for i in 0..10u64 {
        specs.push_back(spec(&s.env, 1_000_000, c.clone(), START + 3600 + i));
    }
    let id =
        s.client
            .create_milestone_latch(&s.funder, &s.worker, &s.token, &specs, &None);
    assert_eq!(s.client.get_latch(&id).unwrap().milestones.len(), 10);
    assert_eq!(balance(&s, &s.client.address), 10_000_000);
}

#[test]
fn invalid_parties_rejected() {
    let s = setup();
    let c = hash_of(&s.env, b"deliverable");
    // Funder == worker.
    assert_eq!(
        s.client.try_create_latch(
            &s.funder,
            &s.funder,
            &s.token,
            &AMOUNT,
            &commit(&s.env, &c),
            &(START + 3600),
            &None
        ),
        Err(Ok(Error::InvalidParties))
    );
    // Arbiter must differ from both parties.
    for bad_arbiter in [&s.funder, &s.worker] {
        assert_eq!(
            s.client.try_create_latch(
                &s.funder,
                &s.worker,
                &s.token,
                &AMOUNT,
                &commit(&s.env, &c),
                &(START + 3600),
                &Some(bad_arbiter.clone())
            ),
            Err(Ok(Error::InvalidParties))
        );
    }
    assert_eq!(s.client.latch_count(), 0);
}

#[test]
fn partial_release_pays_only_proven_milestones() {
    let s = setup();
    let c0 = hash_of(&s.env, b"milestone 0");
    let c1 = hash_of(&s.env, b"milestone 1");
    let specs = vec![
        &s.env,
        spec(&s.env, 60_000_000, c0.clone(), START + 3600),
        spec(&s.env, 40_000_000, c1.clone(), START + 7200),
    ];
    let id =
        s.client
            .create_milestone_latch(&s.funder, &s.worker, &s.token, &specs, &None);

    s.client.submit_proof(&s.worker, &id, &0, &c0);
    assert_eq!(s.client.release(&id), 60_000_000);
    assert_eq!(balance(&s, &s.worker), 60_000_000);
    assert_eq!(balance(&s, &s.client.address), 40_000_000);
    assert_eq!(mstatus(&s, id, 0), MilestoneStatus::Released);
    assert_eq!(mstatus(&s, id, 1), MilestoneStatus::Open);

    // Nothing else proven yet.
    assert_eq!(s.client.try_release(&id), Err(Ok(Error::NotProven)));

    s.client.submit_proof(&s.worker, &id, &1, &c1);
    assert_eq!(s.client.release(&id), 40_000_000);
    assert_eq!(balance(&s, &s.worker), AMOUNT);
    assert_eq!(balance(&s, &s.client.address), 0);
    assert_eq!(s.client.try_release(&id), Err(Ok(Error::AlreadyFinal)));
}

#[test]
fn partial_refund_only_expired_open_leaves_proven() {
    let s = setup();
    let c0 = hash_of(&s.env, b"milestone 0");
    let c1 = hash_of(&s.env, b"milestone 1");
    let specs = vec![
        &s.env,
        spec(&s.env, 60_000_000, c0.clone(), START + 3600),
        spec(&s.env, 40_000_000, c1.clone(), START + 7200),
    ];
    let id =
        s.client
            .create_milestone_latch(&s.funder, &s.worker, &s.token, &specs, &None);

    s.client.submit_proof(&s.worker, &id, &0, &c0);
    s.env.ledger().set_timestamp(START + 7201); // both deadlines passed

    // Only the expired open milestone refunds; the proven one is untouched.
    assert_eq!(s.client.refund(&id), 40_000_000);
    assert_eq!(mstatus(&s, id, 0), MilestoneStatus::Proven);
    assert_eq!(mstatus(&s, id, 1), MilestoneStatus::Refunded);
    assert_eq!(balance(&s, &s.client.address), 60_000_000);
    // Proven money can never be refunded.
    assert_eq!(
        s.client.try_refund(&id),
        Err(Ok(Error::ProofAlreadySubmitted))
    );
    assert_eq!(s.client.release(&id), 60_000_000);
    assert_eq!(balance(&s, &s.client.address), 0);
    assert_eq!(s.client.try_refund(&id), Err(Ok(Error::AlreadyFinal)));
}

#[test]
fn milestone_not_found_rejected() {
    let s = setup();
    let c = hash_of(&s.env, b"deliverable");
    let arbiter = Address::generate(&s.env);
    let id = create_with_arbiter(&s, &c, START + 3600, &arbiter);
    assert_eq!(
        s.client.try_submit_proof(&s.worker, &id, &3, &c),
        Err(Ok(Error::MilestoneNotFound))
    );
    assert_eq!(
        s.client.try_raise_dispute(&s.funder, &id, &3, &c),
        Err(Ok(Error::MilestoneNotFound))
    );
    assert_eq!(
        s.client.try_resolve_dispute(&arbiter, &id, &3, &5000, &c),
        Err(Ok(Error::MilestoneNotFound))
    );
}

// ---- v2: disputes ----

#[test]
fn dispute_split_pays_both_sides_exactly_and_chains() {
    let s = setup();
    let c = hash_of(&s.env, b"deliverable");
    let arbiter = Address::generate(&s.env);
    let id = create_with_arbiter(&s, &c, START + 3600, &arbiter);
    let evidence = hash_of(&s.env, b"evidence: half the work done");
    let ruling = hash_of(&s.env, b"ruling: 70% delivered");

    let head = s.client.raise_dispute(&s.funder, &id, &0, &evidence);
    assert_eq!(mstatus(&s, id, 0), MilestoneStatus::Disputed);
    assert_eq!(s.client.head_hash(), head);

    let (worker_amount, funder_amount) =
        s.client.resolve_dispute(&arbiter, &id, &0, &7000, &ruling);
    assert_eq!((worker_amount, funder_amount), (70_000_000, 30_000_000));
    assert_eq!(worker_amount + funder_amount, AMOUNT);
    assert_eq!(mstatus(&s, id, 0), MilestoneStatus::Resolved);
    assert_eq!(balance(&s, &s.worker), 70_000_000);
    assert_eq!(balance(&s, &s.funder), AMOUNT * 10 - 70_000_000);
    assert_eq!(balance(&s, &s.client.address), 0);

    // Both receipts are chained and bind milestone + split.
    let r0 = s.client.get_receipt(&0).unwrap();
    let r1 = s.client.get_receipt(&1).unwrap();
    assert_eq!(r0.kind, ReceiptKind::Dispute);
    assert_eq!(r0.milestone_index, Some(0));
    assert_eq!(r0.hash, evidence);
    assert_eq!(r1.kind, ReceiptKind::Resolution);
    assert_eq!(r1.milestone_index, Some(0));
    assert_eq!(r1.worker_bps, Some(7000));
    assert_eq!(r1.hash, ruling);
    assert_eq!(r1.prev_hash, r0.receipt_hash);
    assert_eq!(recompute(&s.env, &r0), r0.receipt_hash);
    assert_eq!(recompute(&s.env, &r1), r1.receipt_hash);
    // The split is inside the hash: a different bps does not recompute.
    assert_ne!(
        recompute_with_bps(&s.env, &r1, Some(7001)),
        r1.receipt_hash
    );

    // Resolved is final: no second dispute or resolution.
    assert_eq!(
        s.client.try_raise_dispute(&s.worker, &id, &0, &evidence),
        Err(Ok(Error::AlreadyFinal))
    );
    assert_eq!(
        s.client.try_resolve_dispute(&arbiter, &id, &0, &5000, &ruling),
        Err(Ok(Error::AlreadyFinal))
    );
}

#[test]
fn dispute_bps_edges_and_invalid_bps() {
    let s = setup();
    let c = hash_of(&s.env, b"deliverable");
    let arbiter = Address::generate(&s.env);
    let evidence = hash_of(&s.env, b"evidence");
    let ruling = hash_of(&s.env, b"ruling");

    // bps = 0: everything back to the funder.
    let a = create_with_arbiter(&s, &c, START + 3600, &arbiter);
    s.client.raise_dispute(&s.worker, &a, &0, &evidence);
    assert_eq!(
        s.client.try_resolve_dispute(&arbiter, &a, &0, &10_001, &ruling),
        Err(Ok(Error::InvalidBps))
    );
    assert_eq!(
        s.client.resolve_dispute(&arbiter, &a, &0, &0, &ruling),
        (0, AMOUNT)
    );
    assert_eq!(balance(&s, &s.worker), 0);

    // bps = 10000: everything to the worker.
    let b = create_with_arbiter(&s, &c, START + 3600, &arbiter);
    s.client.raise_dispute(&s.funder, &b, &0, &evidence);
    assert_eq!(
        s.client.resolve_dispute(&arbiter, &b, &0, &10_000, &ruling),
        (AMOUNT, 0)
    );
    assert_eq!(balance(&s, &s.worker), AMOUNT);
    assert_eq!(balance(&s, &s.client.address), 0);
}

#[test]
fn dispute_authorization_rules() {
    let s = setup();
    let c = hash_of(&s.env, b"deliverable");
    let arbiter = Address::generate(&s.env);
    let evidence = hash_of(&s.env, b"evidence");
    let ruling = hash_of(&s.env, b"ruling");

    // No arbiter named: disputes do not exist for this latch.
    let plain = create(&s, &c, START + 3600);
    assert_eq!(
        s.client.try_raise_dispute(&s.funder, &plain, &0, &evidence),
        Err(Ok(Error::NoArbiter))
    );
    assert_eq!(
        s.client.try_resolve_dispute(&arbiter, &plain, &0, &5000, &ruling),
        Err(Ok(Error::NoArbiter))
    );

    let id = create_with_arbiter(&s, &c, START + 3600, &arbiter);
    // Only the two parties may raise; only the named arbiter may resolve,
    // and only once a dispute exists.
    let outsider = Address::generate(&s.env);
    assert_eq!(
        s.client.try_raise_dispute(&outsider, &id, &0, &evidence),
        Err(Ok(Error::NotParty))
    );
    assert_eq!(
        s.client.try_raise_dispute(&arbiter, &id, &0, &evidence),
        Err(Ok(Error::NotParty))
    );
    assert_eq!(
        s.client.try_resolve_dispute(&arbiter, &id, &0, &5000, &ruling),
        Err(Ok(Error::NotDisputed))
    );
    s.client.raise_dispute(&s.worker, &id, &0, &evidence);
    assert_eq!(
        s.client.try_resolve_dispute(&s.funder, &id, &0, &5000, &ruling),
        Err(Ok(Error::NotArbiter))
    );
    assert_eq!(
        s.client.try_resolve_dispute(&outsider, &id, &0, &5000, &ruling),
        Err(Ok(Error::NotArbiter))
    );
    // The real arbiter still can.
    s.client.resolve_dispute(&arbiter, &id, &0, &5000, &ruling);
    assert_eq!(mstatus(&s, id, 0), MilestoneStatus::Resolved);
}

#[test]
fn disputed_milestone_is_frozen_until_resolved() {
    let s = setup();
    let c = hash_of(&s.env, b"deliverable");
    let arbiter = Address::generate(&s.env);
    let evidence = hash_of(&s.env, b"evidence");
    let id = create_with_arbiter(&s, &c, START + 3600, &arbiter);

    s.client.raise_dispute(&s.funder, &id, &0, &evidence);
    // Proof, checkpoint, release all blocked while disputed.
    assert_eq!(
        s.client.try_submit_proof(&s.worker, &id, &0, &c),
        Err(Ok(Error::MilestoneDisputed))
    );
    assert_eq!(
        s.client
            .try_submit_checkpoint(&s.worker, &id, &hash_of(&s.env, b"wip")),
        Err(Ok(Error::NoOpenMilestone))
    );
    assert_eq!(s.client.try_release(&id), Err(Ok(Error::NotProven)));
    assert_eq!(
        s.client.try_raise_dispute(&s.worker, &id, &0, &evidence),
        Err(Ok(Error::MilestoneDisputed))
    );
    // Even past the deadline, refund cannot touch a disputed milestone.
    s.env.ledger().set_timestamp(START + 7200);
    assert_eq!(
        s.client.try_refund(&id),
        Err(Ok(Error::MilestoneDisputed))
    );
    assert_eq!(balance(&s, &s.client.address), AMOUNT);
    // Resolution still settles it after the deadline.
    let ruling = hash_of(&s.env, b"ruling");
    assert_eq!(
        s.client.resolve_dispute(&arbiter, &id, &0, &2500, &ruling),
        (25_000_000, 75_000_000)
    );
    assert_eq!(balance(&s, &s.client.address), 0);
}

#[test]
fn dispute_timing_rules() {
    let s = setup();
    let c = hash_of(&s.env, b"deliverable");
    let arbiter = Address::generate(&s.env);
    let evidence = hash_of(&s.env, b"evidence");

    // Proven milestones cannot be disputed (the hash matched; release is
    // not hostage to a quality argument in this model).
    let proven = create_with_arbiter(&s, &c, START + 3600, &arbiter);
    s.client.submit_proof(&s.worker, &proven, &0, &c);
    assert_eq!(
        s.client.try_raise_dispute(&s.funder, &proven, &0, &evidence),
        Err(Ok(Error::ProofAlreadySubmitted))
    );
    s.client.release(&proven);

    // Dispute exactly at the deadline counts, like proof.
    let at_deadline = create_with_arbiter(&s, &c, START + 3600, &arbiter);
    s.env.ledger().set_timestamp(START + 3600);
    s.client.raise_dispute(&s.worker, &at_deadline, &0, &evidence);
    assert_eq!(mstatus(&s, at_deadline, 0), MilestoneStatus::Disputed);

    // After the deadline a dispute cannot block the refund that is due.
    let late = create_with_arbiter(&s, &c, START + 7200, &arbiter);
    s.env.ledger().set_timestamp(START + 7201);
    assert_eq!(
        s.client.try_raise_dispute(&s.funder, &late, &0, &evidence),
        Err(Ok(Error::DeadlinePassed))
    );
    assert_eq!(s.client.refund(&late), AMOUNT);
}

#[test]
fn large_amount_split_does_not_overflow() {
    let s = setup();
    let c = hash_of(&s.env, b"deliverable");
    let arbiter = Address::generate(&s.env);
    let huge: i128 = i128::MAX / 2;
    token::StellarAssetClient::new(&s.env, &s.token).mint(&s.funder, &huge);
    let id = s.client.create_latch(
        &s.funder,
        &s.worker,
        &s.token,
        &huge,
        &commit(&s.env, &c),
        &(START + 3600),
        &Some(arbiter.clone()),
    );
    s.client
        .raise_dispute(&s.funder, &id, &0, &hash_of(&s.env, b"evidence"));
    // amount * 9999 would overflow i128; the quotient/remainder form must not.
    let (worker_amount, funder_amount) = s.client.resolve_dispute(
        &arbiter,
        &id,
        &0,
        &9999,
        &hash_of(&s.env, b"ruling"),
    );
    assert_eq!(worker_amount + funder_amount, huge);
    assert!(worker_amount > funder_amount && funder_amount > 0);
    assert_eq!(balance(&s, &s.client.address), 0);
}

// ---- v2: funding check, checkpoint cap, TTL bump ----

/// A fee-on-transfer token: `transfer` credits 1 unit less than sent.
#[contract]
pub struct FeeToken;

#[contracttype]
#[derive(Clone)]
enum FeeKey {
    Balance(Address),
}

#[contractimpl]
impl FeeToken {
    pub fn mint(env: Env, to: Address, amount: i128) {
        let key = FeeKey::Balance(to);
        let bal: i128 = env.storage().persistent().get(&key).unwrap_or(0);
        env.storage().persistent().set(&key, &(bal + amount));
    }

    pub fn balance(env: Env, id: Address) -> i128 {
        env.storage()
            .persistent()
            .get(&FeeKey::Balance(id))
            .unwrap_or(0)
    }

    pub fn transfer(env: Env, from: Address, to: Address, amount: i128) {
        from.require_auth();
        let from_key = FeeKey::Balance(from);
        let from_bal: i128 = env.storage().persistent().get(&from_key).unwrap_or(0);
        assert!(from_bal >= amount, "insufficient balance");
        env.storage()
            .persistent()
            .set(&from_key, &(from_bal - amount));
        let to_key = FeeKey::Balance(to);
        let to_bal: i128 = env.storage().persistent().get(&to_key).unwrap_or(0);
        env.storage()
            .persistent()
            .set(&to_key, &(to_bal + amount - 1)); // the fee
    }
}

#[test]
fn fee_on_transfer_funding_is_rejected_and_rolled_back() {
    let s = setup();
    let fee_token = s.env.register(FeeToken, ());
    let fee_client = FeeTokenClient::new(&s.env, &fee_token);
    fee_client.mint(&s.funder, &(AMOUNT * 2));

    let c = hash_of(&s.env, b"deliverable");
    let res = s.client.try_create_latch(
        &s.funder,
        &s.worker,
        &fee_token,
        &AMOUNT,
        &commit(&s.env, &c),
        &(START + 3600),
        &None,
    );
    assert_eq!(res, Err(Ok(Error::Underfunded)));
    // Whole transaction reverted: no latch, no receipt, funder made whole.
    assert_eq!(s.client.latch_count(), 0);
    assert_eq!(s.client.receipt_count(), 0);
    assert_eq!(fee_client.balance(&s.funder), AMOUNT * 2);
    assert_eq!(fee_client.balance(&s.client.address), 0);
}

#[test]
fn checkpoint_cap_is_enforced() {
    let s = setup();
    let c = hash_of(&s.env, b"deliverable");
    let id = create(&s, &c, START + 3600);
    for i in 0..64u32 {
        s.client.submit_checkpoint(
            &s.worker,
            &id,
            &hash_of(&s.env, &i.to_be_bytes()),
        );
    }
    assert_eq!(s.client.get_latch(&id).unwrap().checkpoint_count, 64);
    assert_eq!(s.client.receipt_count(), 64);
    assert_eq!(
        s.client
            .try_submit_checkpoint(&s.worker, &id, &hash_of(&s.env, b"one too many")),
        Err(Ok(Error::CheckpointCapReached))
    );
    assert_eq!(s.client.receipt_count(), 64);
    // The cap does not block proving and getting paid.
    s.client.submit_proof(&s.worker, &id, &0, &c);
    assert_eq!(s.client.release(&id), AMOUNT);
}

#[test]
fn bump_extends_existing_entries_only() {
    let s = setup();
    let c = hash_of(&s.env, b"deliverable");
    let id = create(&s, &c, START + 3600);
    s.client
        .submit_checkpoint(&s.worker, &id, &hash_of(&s.env, b"wip"));

    s.client.bump_latch(&id);
    s.client.bump_receipt(&0);
    assert_eq!(
        s.client.try_bump_latch(&99),
        Err(Ok(Error::LatchNotFound))
    );
    assert_eq!(
        s.client.try_bump_receipt(&99),
        Err(Ok(Error::ReceiptNotFound))
    );
    // Bumping changes no state.
    assert_eq!(mstatus(&s, id, 0), MilestoneStatus::Open);
    assert_eq!(s.client.receipt_count(), 1);
}

#[test]
fn mixed_disputed_expired_and_proven_milestones_settle_independently() {
    let s = setup();
    let c0 = hash_of(&s.env, b"milestone 0");
    let c1 = hash_of(&s.env, b"milestone 1");
    let c2 = hash_of(&s.env, b"milestone 2");
    let arbiter = Address::generate(&s.env);
    let specs = vec![
        &s.env,
        spec(&s.env, 30_000_000, c0.clone(), START + 3600),
        spec(&s.env, 30_000_000, c1.clone(), START + 3600),
        spec(&s.env, 40_000_000, c2.clone(), START + 7200),
    ];
    let id = s.client.create_milestone_latch(
        &s.funder,
        &s.worker,
        &s.token,
        &specs,
        &Some(arbiter.clone()),
    );

    // m0 disputed, m2 proven, m1 left to expire.
    s.client
        .raise_dispute(&s.funder, &id, &0, &hash_of(&s.env, b"evidence"));
    s.client.submit_proof(&s.worker, &id, &2, &c2);
    s.env.ledger().set_timestamp(START + 3601);

    // Refund touches only the expired open milestone.
    assert_eq!(s.client.refund(&id), 30_000_000);
    assert_eq!(mstatus(&s, id, 0), MilestoneStatus::Disputed);
    assert_eq!(mstatus(&s, id, 1), MilestoneStatus::Refunded);
    assert_eq!(mstatus(&s, id, 2), MilestoneStatus::Proven);
    // Release touches only the proven milestone.
    assert_eq!(s.client.release(&id), 40_000_000);
    assert_eq!(balance(&s, &s.client.address), 30_000_000);
    // Resolution settles the disputed remainder exactly.
    assert_eq!(
        s.client
            .resolve_dispute(&arbiter, &id, &0, &5000, &hash_of(&s.env, b"ruling")),
        (15_000_000, 15_000_000)
    );
    assert_eq!(balance(&s, &s.client.address), 0);
    assert_eq!(balance(&s, &s.worker), 55_000_000);
    assert_eq!(s.client.try_release(&id), Err(Ok(Error::AlreadyFinal)));
    assert_eq!(s.client.try_refund(&id), Err(Ok(Error::AlreadyFinal)));
}

#[test]
fn tiny_amount_split_rounds_down_to_zero_worker_share() {
    let s = setup();
    let c = hash_of(&s.env, b"deliverable");
    let arbiter = Address::generate(&s.env);
    // 3 units at 3333 bps: floor(3 * 3333 / 10000) = 0, funder keeps all 3.
    let id = s.client.create_latch(
        &s.funder,
        &s.worker,
        &s.token,
        &3,
        &commit(&s.env, &c),
        &(START + 3600),
        &Some(arbiter.clone()),
    );
    s.client
        .raise_dispute(&s.worker, &id, &0, &hash_of(&s.env, b"evidence"));
    assert_eq!(
        s.client
            .resolve_dispute(&arbiter, &id, &0, &3333, &hash_of(&s.env, b"ruling")),
        (0, 3)
    );
    assert_eq!(balance(&s, &s.client.address), 0);
}

#[test]
fn dispute_and_resolve_require_auth() {
    let s = setup();
    let c = hash_of(&s.env, b"deliverable");
    let arbiter = Address::generate(&s.env);
    let id = create_with_arbiter(&s, &c, START + 3600, &arbiter);
    let evidence = hash_of(&s.env, b"evidence");

    s.env.mock_auths(&[]);
    assert!(s
        .client
        .try_raise_dispute(&s.funder, &id, &0, &evidence)
        .is_err());
    assert_eq!(mstatus(&s, id, 0), MilestoneStatus::Open);

    s.env.mock_all_auths();
    s.client.raise_dispute(&s.funder, &id, &0, &evidence);
    s.env.mock_auths(&[]);
    assert!(s
        .client
        .try_resolve_dispute(&arbiter, &id, &0, &5000, &evidence)
        .is_err());
    assert_eq!(mstatus(&s, id, 0), MilestoneStatus::Disputed);
    assert_eq!(balance(&s, &s.client.address), AMOUNT);
}

// ---- round 11: adversarial gaps (equal deadlines, conservation) ----

#[test]
fn equal_milestone_deadlines_accepted() {
    // Deadlines must be non-decreasing; equality is the boundary the
    // decreasing-deadline rejection test does not pin.
    let s = setup();
    let c = hash_of(&s.env, b"deliverable");
    let specs = vec![
        &s.env,
        spec(&s.env, 30_000_000, c.clone(), START + 3600),
        spec(&s.env, 30_000_000, c.clone(), START + 3600),
        spec(&s.env, 40_000_000, c.clone(), START + 3600),
    ];
    let id = s
        .client
        .create_milestone_latch(&s.funder, &s.worker, &s.token, &specs, &None);
    let latch = s.client.get_latch(&id).unwrap();
    assert_eq!(latch.milestones.len(), 3);
    for m in latch.milestones.iter() {
        assert_eq!(m.deadline, START + 3600);
    }
    assert_eq!(balance(&s, &s.client.address), AMOUNT);
}

#[test]
fn split_conservation_matrix() {
    // Property-style, deterministic, no new crates: for every amount/bps
    // pair the worker share is floor(amount*bps/10000), both shares are
    // non-negative, and they sum to the milestone amount exactly.
    let s = setup();
    let c = hash_of(&s.env, b"deliverable");
    let arbiter = Address::generate(&s.env);
    let evidence = hash_of(&s.env, b"evidence");
    let ruling = hash_of(&s.env, b"ruling");
    let amounts: [i128; 5] = [1, 3, 10, 99, 999_983];
    let bps_values: [u32; 5] = [0, 1, 3333, 9999, 10000];
    let mut expected_worker: i128 = 0;
    for amount in amounts {
        for bps in bps_values {
            let id = s.client.create_latch(
                &s.funder,
                &s.worker,
                &s.token,
                &amount,
                &commit(&s.env, &c),
                &(START + 3600),
                &Some(arbiter.clone()),
            );
            s.client.raise_dispute(&s.funder, &id, &0, &evidence);
            let (worker_amount, funder_amount) =
                s.client.resolve_dispute(&arbiter, &id, &0, &bps, &ruling);
            assert_eq!(worker_amount, amount * bps as i128 / 10_000);
            assert!(worker_amount >= 0 && funder_amount >= 0);
            assert_eq!(worker_amount + funder_amount, amount);
            // Each latch settles fully before the next: nothing is left
            // pooled in the contract between iterations.
            assert_eq!(balance(&s, &s.client.address), 0);
            expected_worker += worker_amount;
            assert_eq!(balance(&s, &s.worker), expected_worker);
        }
    }
}

#[test]
fn cross_latch_conservation_interleaved_settlement() {
    // Three latches share one pooled token balance; interleaved release,
    // refund, and dispute resolution must leave the contract holding
    // exactly the unsettled sum after every step.
    let s = setup();
    let c = hash_of(&s.env, b"deliverable");
    let arbiter = Address::generate(&s.env);
    let a = create(&s, &c, START + 3600); // AMOUNT, will release
    let b = create(&s, &c, START + 3600); // AMOUNT, will refund
    let d = create_with_arbiter(&s, &c, START + 7200, &arbiter); // AMOUNT, will resolve
    assert_eq!(balance(&s, &s.client.address), AMOUNT * 3);

    s.client.submit_proof(&s.worker, &a, &0, &c);
    assert_eq!(s.client.release(&a), AMOUNT);
    assert_eq!(balance(&s, &s.worker), AMOUNT);
    assert_eq!(balance(&s, &s.client.address), AMOUNT * 2);

    s.client
        .raise_dispute(&s.worker, &d, &0, &hash_of(&s.env, b"evidence"));
    s.env.ledger().set_timestamp(START + 3601);
    assert_eq!(s.client.refund(&b), AMOUNT);
    assert_eq!(balance(&s, &s.client.address), AMOUNT);
    // The disputed latch is the only unsettled escrow left.
    assert_eq!(mstatus(&s, d, 0), MilestoneStatus::Disputed);

    assert_eq!(
        s.client
            .resolve_dispute(&arbiter, &d, &0, &7000, &hash_of(&s.env, b"ruling")),
        (70_000_000, 30_000_000)
    );
    assert_eq!(balance(&s, &s.client.address), 0);
    assert_eq!(balance(&s, &s.worker), AMOUNT + 70_000_000);
    // Funder: funded 3*AMOUNT, got AMOUNT refund + 30% of the dispute back.
    assert_eq!(
        balance(&s, &s.funder),
        AMOUNT * 10 - AMOUNT * 3 + AMOUNT + 30_000_000
    );
}

#[test]
fn repeat_refund_after_partial_refund_moves_nothing() {
    // Partial release repeat is covered elsewhere; pin the refund twin:
    // after refunding the only expired milestone, a second refund while
    // another milestone is still unexpired fails and moves nothing.
    let s = setup();
    let c = hash_of(&s.env, b"deliverable");
    let specs = vec![
        &s.env,
        spec(&s.env, 60_000_000, c.clone(), START + 3600),
        spec(&s.env, 40_000_000, c.clone(), START + 7200),
    ];
    let id = s
        .client
        .create_milestone_latch(&s.funder, &s.worker, &s.token, &specs, &None);
    s.env.ledger().set_timestamp(START + 3601);
    assert_eq!(s.client.refund(&id), 60_000_000);
    let receipts = s.client.receipt_count();
    let head = s.client.head_hash();
    assert_eq!(
        s.client.try_refund(&id),
        Err(Ok(Error::DeadlineNotReached))
    );
    assert_eq!(balance(&s, &s.client.address), 40_000_000);
    assert_eq!(s.client.receipt_count(), receipts);
    assert_eq!(s.client.head_hash(), head);
    assert_eq!(mstatus(&s, id, 1), MilestoneStatus::Open);
}

#[test]
fn timeout_boundary_preserves_funds_and_rejects_late_ruling() {
    let s = setup();
    let arb = Address::generate(&s.env);
    let h = hash_of(&s.env, b"evidence");
    let id = create_with_arbiter(&s, &h, START + 60, &arb);
    s.env.ledger().set_timestamp(START + 51);
    s.client.raise_dispute(&s.worker, &id, &0, &h);
    let at = START + 51 + 604_800;
    let m = s.client.get_latch(&id).unwrap().milestones.get(0).unwrap();
    assert_eq!(m.resolve_by, Some(at));
    s.env.ledger().set_timestamp(at - 1);
    assert_eq!(s.client.try_timeout_dispute(&id, &0), Err(Ok(Error::RefereeWindowOpen)));
    assert_eq!(balance(&s, &s.client.address), AMOUNT);
    s.env.ledger().set_timestamp(at);
    assert_eq!(s.client.try_resolve_dispute(&arb, &id, &0, &8000, &h), Err(Ok(Error::RefereeWindowClosed)));
    assert_eq!(s.client.receipt_count(), 1);
    assert_eq!(s.client.timeout_dispute(&id, &0), (AMOUNT / 2, AMOUNT / 2));
    assert!(s.env.auths().is_empty());
    assert_eq!(balance(&s, &s.worker), AMOUNT / 2);
    assert_eq!(balance(&s, &s.funder), 10 * AMOUNT - AMOUNT / 2);
    assert_eq!(balance(&s, &s.client.address), 0);
    let r = s.client.get_receipt(&1).unwrap();
    assert_eq!(r.kind, ReceiptKind::Timeout);
    assert_eq!(r.worker_bps, Some(5000));
    assert_eq!(r.hash, hash_of(&s.env, b"LedgerLatch/timeout/v1"));
    assert_eq!(recompute(&s.env, &r), s.client.head_hash());
    assert_eq!(s.client.try_timeout_dispute(&id, &0), Err(Ok(Error::AlreadyFinal)));
    assert_eq!(s.client.try_resolve_dispute(&arb, &id, &0, &0, &h), Err(Ok(Error::AlreadyFinal)));
    assert_eq!(s.client.receipt_count(), 2);
}

#[test]
fn timely_referee_ruling_excludes_timeout() {
    let s = setup();
    let arb = Address::generate(&s.env);
    let h = hash_of(&s.env, b"ruling");
    let id = create_with_arbiter(&s, &h, START + 60, &arb);
    s.client.raise_dispute(&s.funder, &id, &0, &h);
    s.env.ledger().set_timestamp(START + 604_799);
    assert_eq!(s.client.resolve_dispute(&arb, &id, &0, &7000, &h), (70_000_000,30_000_000));
    s.env.ledger().set_timestamp(START + 604_801);
    assert_eq!(s.client.try_timeout_dispute(&id, &0), Err(Ok(Error::AlreadyFinal)));
    assert_eq!(s.client.get_receipt(&1).unwrap().kind, ReceiptKind::Resolution);
}

#[test]
fn timeout_is_per_milestone_and_rounds_remaining_stroop_to_payer() {
    let s = setup();
    let arb = Address::generate(&s.env);
    let h = hash_of(&s.env, b"a");
    let specs = vec![&s.env, spec(&s.env, 5, h.clone(), START + 60),
        spec(&s.env, 8, hash_of(&s.env, b"b"), START + 60)];
    let id = s.client.create_milestone_latch(&s.funder, &s.worker, &s.token, &specs, &Some(arb));
    assert_eq!(s.client.try_timeout_dispute(&id, &0), Err(Ok(Error::NotDisputed)));
    s.client.raise_dispute(&s.funder, &id, &0, &h);
    s.env.ledger().set_timestamp(START + 30);
    s.client.raise_dispute(&s.worker, &id, &1, &h);
    s.env.ledger().set_timestamp(START + 604_810);
    assert_eq!(s.client.timeout_dispute(&id, &0), (2,3));
    assert_eq!(s.client.try_timeout_dispute(&id, &1), Err(Ok(Error::RefereeWindowOpen)));
    assert_eq!(balance(&s, &s.client.address), 8);
    s.env.ledger().set_timestamp(START + 604_830);
    assert_eq!(s.client.timeout_dispute(&id, &1), (4,4));
    assert_eq!(balance(&s, &s.worker), 6);
    assert_eq!(balance(&s, &s.funder), AMOUNT * 10 - 6);
}

#[test]
fn timeout_never_applies_to_proven_or_expired_open_milestones() {
    let s = setup();
    let h = hash_of(&s.env, b"file");
    let a = create(&s, &h, START + 12);
    let b = create(&s, &h, START + 12);
    s.client.submit_proof(&s.worker, &a, &0, &h);
    s.env.ledger().set_timestamp(START + 700_000);
    for id in [a,b] {
        assert_eq!(s.client.try_timeout_dispute(&id, &0), Err(Ok(Error::NotDisputed)));
    }
    assert_eq!(s.client.release(&a), AMOUNT);
    assert_eq!(s.client.refund(&b), AMOUNT);
}

#[test]
fn terms_digest_survives_payment_and_is_optional() {
    let s = setup();
    let h = hash_of(&s.env, b"file");
    let terms = hash_of(&s.env, b"terms v1");
    let specs = vec![&s.env, spec(&s.env, AMOUNT, h.clone(), START + 60)];
    let id = s.client.create_with_terms(&s.funder, &s.worker, &s.token, &specs, &None, &terms);
    assert_eq!(s.client.try_submit_proof(&s.worker, &id, &0, &terms), Err(Ok(Error::WrongProof)));
    s.client.submit_proof(&s.worker, &id, &0, &h);
    s.client.release(&id);
    assert_eq!(s.client.get_latch(&id).unwrap().terms_hash, Some(terms));
    let plain = create(&s, &h, START + 60);
    assert_eq!(s.client.get_latch(&plain).unwrap().terms_hash, None);
}
