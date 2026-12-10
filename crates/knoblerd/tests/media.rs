use knobler_store::{Payload, Store};
use knoblerd::media::{UploadError, Uploads, hash_hex, parse_hash};
use sha2::{Digest, Sha256};

fn data(n: usize) -> Vec<u8> {
    (0..n).map(|i| (i * 31 % 251) as u8).collect()
}

fn hash(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

fn setup() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("store")).unwrap();
    (dir, store)
}

#[test]
fn interrupted_upload_resumes_and_hash_matches() {
    let (dir, mut store) = setup();
    let bytes = data(300_000); // above the inline limit, so it lands in the CAS
    let h = hash(&bytes);
    let uploads = Uploads::open(dir.path()).unwrap();
    assert_eq!(uploads.begin(&h, bytes.len() as u64).unwrap(), 0);
    assert_eq!(uploads.append(&h, 0, &bytes[..100_000]).unwrap(), 100_000);
    drop(uploads); // connection / daemon dies mid-transfer

    let uploads = Uploads::open(dir.path()).unwrap();
    let resume = uploads.begin(&h, bytes.len() as u64).unwrap();
    assert_eq!(resume, 100_000);
    // A retried chunk at a stale offset is refused with the true offset.
    assert!(matches!(
        uploads.append(&h, 0, &bytes[..10]),
        Err(UploadError::Offset { expected: 100_000 })
    ));
    uploads
        .append(&h, resume, &bytes[100_000..250_000])
        .unwrap();
    assert!(matches!(
        uploads.finish(&h, &mut store, "p1", "2026-01-01T00:00:00Z", "op1"),
        Err(UploadError::Incomplete { .. })
    ));
    uploads.append(&h, 250_000, &bytes[250_000..]).unwrap();
    let event = uploads
        .finish(&h, &mut store, "p1", "2026-01-01T00:00:00Z", "op1")
        .unwrap();
    assert_eq!(event.entity_id, hash_hex(&h));
    let Payload::Attachment(stored) = &event.payload else {
        panic!("expected CAS payload")
    };
    assert_eq!(stored, &h, "CAS name is the SHA-256 of the file");
    let back = store.read_payload(&event.payload).unwrap();
    assert_eq!(hash(&back), h);
    assert_eq!(back, bytes);
    // Retrying the finish is idempotent.
    let retry = uploads
        .finish(&h, &mut store, "p1", "2026-01-01T00:00:00Z", "op1")
        .unwrap();
    assert_eq!(retry.seq, event.seq);
    let again = uploads.begin(&h, bytes.len() as u64).unwrap();
    assert_eq!(again, 0);
}

#[test]
fn corrupt_upload_is_rejected_and_discarded() {
    let (dir, mut store) = setup();
    let bytes = data(5000);
    let h = hash(&bytes);
    let uploads = Uploads::open(dir.path()).unwrap();
    uploads.begin(&h, 5000).unwrap();
    let mut bad = bytes.clone();
    bad[17] ^= 1;
    uploads.append(&h, 0, &bad).unwrap();
    assert!(matches!(
        uploads.finish(&h, &mut store, "p1", "2026-01-01T00:00:00Z", "op2"),
        Err(UploadError::HashMismatch)
    ));
    assert_eq!(uploads.begin(&h, 5000).unwrap(), 0, "stage was discarded");
}

#[test]
fn small_file_is_stored_inline_and_overrun_refused() {
    let (dir, mut store) = setup();
    let bytes = data(1000);
    let h = hash(&bytes);
    let uploads = Uploads::open(dir.path()).unwrap();
    uploads.begin(&h, 1000).unwrap();
    assert!(matches!(
        uploads.append(&h, 0, &data(1001)),
        Err(UploadError::Overrun)
    ));
    uploads.append(&h, 0, &bytes).unwrap();
    let event = uploads
        .finish(&h, &mut store, "p1", "2026-01-01T00:00:00Z", "op3")
        .unwrap();
    assert_eq!(store.read_payload(&event.payload).unwrap(), bytes);
    assert_eq!(parse_hash(&hash_hex(&h)), Some(h));
    assert!(matches!(
        uploads.offset(&hash(b"x")),
        Err(UploadError::Unknown)
    ));
}

#[test]
fn empty_upload_finishes() {
    let (dir, mut store) = setup();
    let h = hash(b"");
    let uploads = Uploads::open(dir.path()).unwrap();
    assert_eq!(uploads.begin(&h, 0).unwrap(), 0);
    let event = uploads
        .finish(&h, &mut store, "p1", "2026-01-01T00:00:00Z", "op0")
        .unwrap();
    assert!(store.read_payload(&event.payload).unwrap().is_empty());
}
