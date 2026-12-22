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
    assert_eq!(latch.amount, AMOUNT);
    assert_eq!(latch.proof_commitment, commitment);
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
fn unknown_latch_rejected() {
    let s = setup();
    assert_eq!(s.client.try_release(&99), Err(Ok(Error::LatchNotFound)));
    assert_eq!(s.client.try_refund(&99), Err(Ok(Error::LatchNotFound)));
    assert!(s.client.get_latch(&99).is_none());
}
