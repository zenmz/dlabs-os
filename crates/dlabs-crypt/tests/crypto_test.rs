#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;

use dlabs_crypt::{Encrypter, Key, hash_pin, verify_pin};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct VectorFile {
    primary_key: String,
    previous_key: String,
    cases: Vec<VectorCase>,
    bcrypt: Vec<BcryptCase>,
}

#[allow(dead_code)]
#[derive(Debug, Deserialize)]
struct VectorCase {
    name: String,
    plaintext: String,
    encrypted: String,
    key: String,
    serialized: bool,
}

#[derive(Debug, Deserialize)]
struct BcryptCase {
    pin: String,
    hash: String,
}

fn load_vectors() -> VectorFile {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let path = manifest_dir.join("tests/vectors/laravel_vectors.json");
    let content = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("Failed to read vectors at {}: {e}", path.display()));
    serde_json::from_str(&content).expect("Failed to parse vector JSON")
}

#[test]
fn test_decrypt_php_generated_vectors() {
    let vectors = load_vectors();
    let encrypter = Encrypter::from_env(&vectors.primary_key, Some(&vectors.previous_key))
        .expect("Failed to create encrypter from keys");

    for case in &vectors.cases {
        let decrypted = encrypter
            .decrypt_string(&case.encrypted)
            .unwrap_or_else(|e| panic!("Failed to decrypt case '{}': {e}", case.name));

        assert_eq!(
            decrypted, case.plaintext,
            "Decrypted plaintext mismatch for case '{}'",
            case.name
        );
    }
}

#[test]
fn test_rust_ciphertext_keeps_the_laravel_envelope_and_round_trips() {
    // PHP left the product with Laravel, so the guarantee is the envelope format it wrote and
    // `test_decrypt_php_generated_vectors` still reads: same JSON shape, same base64 fields.
    let vectors = load_vectors();
    let encrypter = Encrypter::from_env(&vectors.primary_key, None).expect("Failed to create encrypter");

    let plaintexts = [
        "Rust to PHP test string",
        "P@ssw0rd!#$*&^",
        "Halo dari Rust ke Laravel PHP! 🇮🇩",
        r#"{"type":"auth","token":"abc-xyz-123"}"#,
    ];

    for plaintext in plaintexts {
        let encrypted = encrypter.encrypt_string(plaintext).expect("Failed to encrypt in Rust");
        let outer = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, encrypted.as_bytes())
            .expect("envelope is base64");
        let envelope: serde_json::Value = serde_json::from_slice(&outer).expect("envelope is JSON");
        let field_len = |field: &str| envelope.get(field).and_then(|v| v.as_str()).map(str::len);
        assert_eq!(field_len("iv"), Some(24), "Laravel envelope iv is a base64 16-byte value");
        assert_eq!(field_len("mac"), Some(64), "Laravel envelope mac is a hex HMAC-SHA256");
        assert!(field_len("value").is_some_and(|len| len > 0), "Laravel envelope value carries the ciphertext");
        assert_eq!(envelope.get("tag").and_then(|v| v.as_str()).unwrap_or(""), "");

        assert_eq!(
            encrypter.decrypt_string(&encrypted).expect("Rust decrypts its own ciphertext"),
            plaintext
        );
    }
}

#[test]
fn test_verify_php_bcrypt_hashes() {
    let vectors = load_vectors();
    for case in &vectors.bcrypt {
        let valid = verify_pin(&case.pin, &case.hash).expect("Bcrypt verify failed");
        assert!(
            valid,
            "PIN '{}' failed to verify against PHP hash '{}'",
            case.pin, case.hash
        );

        let invalid = verify_pin("wrong-pin", &case.hash).expect("Bcrypt verify failed");
        assert!(!invalid, "Wrong PIN unexpectedly verified!");
    }
}

#[test]
fn test_rust_bcrypt_hashes_are_laravel_shaped_and_verify() {
    for pin in ["1234", "987654", "secret-pin-42"] {
        let hash = hash_pin(pin, Some(10)).expect("Failed to hash pin in Rust");
        assert!(hash.starts_with("$2y$10$"), "Laravel hashes use the $2y$ prefix and the requested cost: {hash}");
        assert_eq!(hash.len(), 60, "bcrypt hashes are 60 characters");
        assert!(verify_pin(pin, &hash).expect("Bcrypt verify failed"));
        assert!(!verify_pin("wrong-pin", &hash).expect("Bcrypt verify failed"));
    }
}

#[test]
fn test_tampered_ciphertext_fails() {
    let key = Key::parse("base64:7QF2PN0ZwgbOvdYGCnX1iK/4BT6bl19hOBNVVTvmj4w=").unwrap();
    let encrypter = Encrypter::new(key, vec![]);

    let encrypted = encrypter.encrypt_string("hello world").unwrap();

    // Tamper with base64 envelope
    let mut bytes = base64::Engine::decode(
        &base64::engine::general_purpose::STANDARD,
        encrypted.as_bytes(),
    )
    .unwrap();
    if let Some(b) = bytes.last_mut() {
        *b ^= 0xFF;
    }
    let tampered = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &bytes);

    assert!(encrypter.decrypt_string(&tampered).is_err());
}

#[test]
fn test_wrong_key_fails_with_mac_mismatch() {
    let key1 = Key::parse("base64:7QF2PN0ZwgbOvdYGCnX1iK/4BT6bl19hOBNVVTvmj4w=").unwrap();
    let key2 = Key::parse("base64:/Jg4F3YkwcjRxCCC3cvNxqfqDc0f903F0FeFXWdzFwc=").unwrap();

    let enc1 = Encrypter::new(key1, vec![]);
    let enc2 = Encrypter::new(key2, vec![]);

    let encrypted = enc1.encrypt_string("confidential data").unwrap();
    let err = enc2.decrypt_string(&encrypted).unwrap_err();
    assert!(matches!(err, dlabs_crypt::CryptoError::MacMismatch));
}
