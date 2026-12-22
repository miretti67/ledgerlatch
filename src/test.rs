use super::*;
use soroban_sdk::{
    testutils::{Address as _, Ledger as _},
    token, Address, Bytes, BytesN, Env,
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

fn balance(s: &Setup, who: &Address) -> i128 {
    token::Client::new(&s.env, &s.token).balance(who)
}

fn create(s: &Setup, commitment: &BytesN<32>, deadline: u64) -> u64 {
    s.client.create_latch(
        &s.funder,
        &s.worker,
        &s.token,
        &AMOUNT,
        commitment,
        &deadline,
    )
}

#[test]
fn create_locks_funds_and_stores_latch() {
    let s = setup();
    let commitment = hash_of(&s.env, b"final deliverable v1");
    let id = create(&s, &commitment, START + 3600);

    assert_eq!(id, 0);
    assert_eq!(s.client.latch_count(), 1);
    assert_eq!(balance(&s, &s.funder), AMOUNT * 10 - AMOUNT);
    assert_eq!(balance(&s, &s.client.address), AMOUNT);

    let latch = s.client.get_latch(&id).unwrap();
    assert_eq!(latch.funder, s.funder);
    assert_eq!(latch.worker, s.worker);
    assert_eq!(latch.token, s.token);
    assert_eq!(latch.amount, AMOUNT);
    assert_eq!(latch.proof_commitment, commitment);
    assert_eq!(latch.deadline, START + 3600);
    assert_eq!(latch.created_at, START);
    assert_eq!(latch.status, Status::Open);
}

#[test]
fn happy_path_prove_then_release_pays_worker() {
    let s = setup();
    let commitment = hash_of(&s.env, b"final deliverable v1");
    let id = create(&s, &commitment, START + 3600);

    let head = s.client.submit_proof(&s.worker, &id, &commitment);
    assert_eq!(s.client.get_latch(&id).unwrap().status, Status::Proven);
    assert_eq!(s.client.head_hash(), head);
    assert_eq!(s.client.receipt_count(), 1);

    s.client.release(&id);
    assert_eq!(s.client.get_latch(&id).unwrap().status, Status::Released);
    assert_eq!(balance(&s, &s.worker), AMOUNT);
    assert_eq!(balance(&s, &s.client.address), 0);
}

#[test]
fn wrong_hash_is_rejected_and_records_nothing() {
    let s = setup();
    let commitment = hash_of(&s.env, b"final deliverable v1");
    let id = create(&s, &commitment, START + 3600);

    let wrong = hash_of(&s.env, b"some other file");
    let res = s.client.try_submit_proof(&s.worker, &id, &wrong);
    assert_eq!(res, Err(Ok(Error::WrongProof)));
    assert_eq!(s.client.receipt_count(), 0);
    assert_eq!(s.client.get_latch(&id).unwrap().status, Status::Open);
    // Still locked: release must fail too.
    assert_eq!(s.client.try_release(&id), Err(Ok(Error::NotProven)));
}

#[test]
fn double_release_is_rejected() {
    let s = setup();
    let commitment = hash_of(&s.env, b"deliverable");
    let id = create(&s, &commitment, START + 3600);
    s.client.submit_proof(&s.worker, &id, &commitment);
    s.client.release(&id);

    assert_eq!(s.client.try_release(&id), Err(Ok(Error::AlreadyFinal)));
    assert_eq!(s.client.try_refund(&id), Err(Ok(Error::AlreadyFinal)));
    assert_eq!(balance(&s, &s.worker), AMOUNT); // paid exactly once
}

#[test]
fn refund_after_deadline_without_proof() {
    let s = setup();
    let commitment = hash_of(&s.env, b"never delivered");
    let id = create(&s, &commitment, START + 3600);

    // Too early.
    assert_eq!(
        s.client.try_refund(&id),
        Err(Ok(Error::DeadlineNotReached))
    );

    s.env.ledger().set_timestamp(START + 3601);
    // Late proof no longer counts.
    assert_eq!(
        s.client.try_submit_proof(&s.worker, &id, &commitment),
        Err(Ok(Error::DeadlinePassed))
    );

    s.client.refund(&id);
    assert_eq!(s.client.get_latch(&id).unwrap().status, Status::Refunded);
    assert_eq!(balance(&s, &s.funder), AMOUNT * 10);
    assert_eq!(balance(&s, &s.client.address), 0);
    // Double refund rejected.
    assert_eq!(s.client.try_refund(&id), Err(Ok(Error::AlreadyFinal)));
}

#[test]
fn proven_latch_cannot_be_refunded() {
    let s = setup();
    let commitment = hash_of(&s.env, b"deliverable");
    let id = create(&s, &commitment, START + 3600);
    s.client.submit_proof(&s.worker, &id, &commitment);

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
    let commitment = hash_of(&s.env, b"final deliverable v1");
    let id = create(&s, &commitment, START + 3600);

    let cp1 = hash_of(&s.env, b"checkpoint: draft");
    let cp2 = hash_of(&s.env, b"checkpoint: revision");
    s.client.submit_checkpoint(&s.worker, &id, &cp1);
    s.env.ledger().set_timestamp(START + 60);
    s.client.submit_checkpoint(&s.worker, &id, &cp2);
    s.env.ledger().set_timestamp(START + 120);
    let head = s.client.submit_proof(&s.worker, &id, &commitment);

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
    assert_eq!(r2.kind, ReceiptKind::Proof);
    assert_eq!(r2.hash, commitment);

    // Independently recompute every receipt hash from its preimage spec:
    // SHA-256(prev_hash || latch_id_be64 || kind_byte || hash || ts_be64).
    for r in [&r0, &r1, &r2] {
        let mut preimage = Bytes::new(&s.env);
        preimage.append(&Bytes::from_slice(&s.env, &r.prev_hash.to_array()));
        preimage.append(&Bytes::from_slice(&s.env, &r.latch_id.to_be_bytes()));
        preimage.push_back(match r.kind {
            ReceiptKind::Checkpoint => 0u8,
            ReceiptKind::Proof => 1u8,
        });
        preimage.append(&Bytes::from_slice(&s.env, &r.hash.to_array()));
        preimage.append(&Bytes::from_slice(&s.env, &r.timestamp.to_be_bytes()));
        let recomputed: BytesN<32> = s.env.crypto().sha256(&preimage).into();
        assert_eq!(recomputed, r.receipt_hash);
    }
}

#[test]
fn checkpoint_alone_does_not_unlock_release() {
    let s = setup();
    let commitment = hash_of(&s.env, b"deliverable");
    let id = create(&s, &commitment, START + 3600);
    s.client
        .submit_checkpoint(&s.worker, &id, &hash_of(&s.env, b"wip"));
    assert_eq!(s.client.try_release(&id), Err(Ok(Error::NotProven)));
}

#[test]
fn only_named_worker_can_submit() {
    let s = setup();
    let commitment = hash_of(&s.env, b"deliverable");
    let id = create(&s, &commitment, START + 3600);
    let impostor = Address::generate(&s.env);
    assert_eq!(
        s.client.try_submit_proof(&impostor, &id, &commitment),
        Err(Ok(Error::NotWorker))
    );
    assert_eq!(
        s.client
            .try_submit_checkpoint(&impostor, &id, &commitment),
        Err(Ok(Error::NotWorker))
    );
}

#[test]
fn invalid_create_params_rejected() {
    let s = setup();
    let commitment = hash_of(&s.env, b"deliverable");
    assert_eq!(
        s.client.try_create_latch(
            &s.funder,
            &s.worker,
            &s.token,
            &0,
            &commitment,
            &(START + 3600)
        ),
        Err(Ok(Error::InvalidAmount))
    );
    assert_eq!(
        s.client.try_create_latch(
            &s.funder,
            &s.worker,
            &s.token,
            &AMOUNT,
            &commitment,
            &START // deadline not in the future
        ),
        Err(Ok(Error::InvalidDeadline))
    );
    assert_eq!(s.client.latch_count(), 0);
}

#[test]
fn deadline_boundary_is_inclusive_for_proof() {
    let s = setup();
    let commitment = hash_of(&s.env, b"deliverable");
    let id = create(&s, &commitment, START + 3600);

    // Exactly at the deadline: refund is not yet open, proof still counts.
    s.env.ledger().set_timestamp(START + 3600);
    assert_eq!(
        s.client.try_refund(&id),
        Err(Ok(Error::DeadlineNotReached))
    );
    s.client.submit_proof(&s.worker, &id, &commitment);
    assert_eq!(s.client.get_latch(&id).unwrap().status, Status::Proven);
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
    let commitment = hash_of(&s.env, b"deliverable");
    s.env.mock_auths(&[]);
    let res = s.client.try_create_latch(
        &s.funder,
        &s.worker,
        &s.token,
        &AMOUNT,
        &commitment,
        &(START + 3600),
    );
    assert!(res.is_err(), "unauthenticated create must fail: {res:?}");
    assert_eq!(s.client.latch_count(), 0);

    // Positive control + unauthenticated proof submission.
    s.env.mock_all_auths();
    let id = create(&s, &commitment, START + 3600);
    s.env.mock_auths(&[]);
    let res = s.client.try_submit_proof(&s.worker, &id, &commitment);
    assert!(res.is_err(), "unauthenticated proof must fail: {res:?}");
    assert_eq!(s.client.receipt_count(), 0);
    assert_eq!(s.client.get_latch(&id).unwrap().status, Status::Open);
}

#[test]
fn failed_funding_leaves_no_partial_latch() {
    let s = setup();
    let commitment = hash_of(&s.env, b"deliverable");
    let broke = Address::generate(&s.env); // zero balance
    let res = s.client.try_create_latch(
        &broke,
        &s.worker,
        &s.token,
        &AMOUNT,
        &commitment,
        &(START + 3600),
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
    let head = s.client.submit_proof(&s.worker, &b, &c_b);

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
    assert_eq!(s.client.get_latch(&a).unwrap().status, Status::Open);
}

#[test]
fn second_proof_and_post_final_work_are_rejected() {
    let s = setup();
    let commitment = hash_of(&s.env, b"deliverable");
    let id = create(&s, &commitment, START + 3600);
    let head = s.client.submit_proof(&s.worker, &id, &commitment);

    // Duplicate proof / checkpoint after Proven: nothing appended.
    assert_eq!(
        s.client.try_submit_proof(&s.worker, &id, &commitment),
        Err(Ok(Error::ProofAlreadySubmitted))
    );
    assert_eq!(
        s.client
            .try_submit_checkpoint(&s.worker, &id, &hash_of(&s.env, b"late")),
        Err(Ok(Error::ProofAlreadySubmitted))
    );
    assert_eq!(s.client.receipt_count(), 1);
    assert_eq!(s.client.head_hash(), head);

    // After release, the receipt log is closed for this latch.
    s.client.release(&id);
    assert_eq!(
        s.client.try_submit_proof(&s.worker, &id, &commitment),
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
    let commitment = hash_of(&s.env, b"never delivered");
    let id = create(&s, &commitment, START + 3600);

    // Checkpoint exactly at the deadline counts; one second later it does not.
    s.env.ledger().set_timestamp(START + 3600);
    s.client
        .submit_checkpoint(&s.worker, &id, &hash_of(&s.env, b"last minute"));
    let r = s.client.get_receipt(&0).unwrap();
    assert_eq!(r.timestamp, START + 3600);
    assert_eq!(s.client.get_latch(&id).unwrap().status, Status::Open);

    s.env.ledger().set_timestamp(START + 3601);
    assert_eq!(
        s.client
            .try_submit_checkpoint(&s.worker, &id, &hash_of(&s.env, b"too late")),
        Err(Ok(Error::DeadlinePassed))
    );
    assert_eq!(s.client.receipt_count(), 1);

    s.client.refund(&id);
    assert_eq!(
        s.client.try_submit_proof(&s.worker, &id, &commitment),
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

    let commitment = hash_of(&s.env, b"deliverable");
    assert_eq!(
        s.client.try_create_latch(
            &s.funder,
            &s.worker,
            &s.token,
            &-AMOUNT,
            &commitment,
            &(START + 3600)
        ),
        Err(Ok(Error::InvalidAmount))
    );
    assert_eq!(s.client.latch_count(), 0);
}

#[test]
fn lifecycle_events_are_emitted_once_and_not_on_failure() {
    use soroban_sdk::testutils::Events as _;
    let s = setup();
    let commitment = hash_of(&s.env, b"deliverable");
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
    let id = create(&s, &commitment, START + 3600);
    assert_eq!(ours(&s), 1); // Created

    // Failed calls emit nothing from this contract.
    let _ = s
        .client
        .try_submit_proof(&s.worker, &id, &hash_of(&s.env, b"wrong"));
    assert_eq!(ours(&s), 0);
    let _ = s.client.try_refund(&id);
    assert_eq!(ours(&s), 0);

    s.client.submit_proof(&s.worker, &id, &commitment);
    assert_eq!(ours(&s), 1); // Proven
    s.client.release(&id);
    assert_eq!(ours(&s), 1); // Released
}
