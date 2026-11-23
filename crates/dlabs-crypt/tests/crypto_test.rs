#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;
use std::process::Command;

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
fn test_rust_encrypted_values_decrypt_in_php() {
    let vectors = load_vectors();
    let encrypter =
        Encrypter::from_env(&vectors.primary_key, None).expect("Failed to create encrypter");

    let test_plaintexts = [
        "Rust to PHP test string",
        "P@ssw0rd!#$*&^",
        "Halo dari Rust ke Laravel PHP! 🇮🇩",
        "{\"type\":\"auth\",\"token\":\"abc-xyz-123\"}",
    ];

    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let workspace_root = manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .expect("Failed to find workspace root");
    let autoload_path = workspace_root.join("vendor/autoload.php");

    for plaintext in test_plaintexts {
        let encrypted_in_rust = encrypter
            .encrypt_string(plaintext)
            .expect("Failed to encrypt in Rust");

        // Decrypt using PHP CLI
        let php_script = format!(
            r#"
require '{}';
$key = base64_decode(substr('{}', 7));
$enc = new \Illuminate\Encryption\Encrypter($key, 'aes-256-cbc');
$decrypted = $enc->decryptString('{}');
echo $decrypted;
"#,
            autoload_path.display(),
            vectors.primary_key,
            encrypted_in_rust
        );

        let output = Command::new("php")
            .args(["-r", &php_script])
            .current_dir(workspace_root)
            .output()
            .expect("Failed to execute php process");

        assert!(
            output.status.success(),
            "PHP decrypt script failed.\nStdout: {}\nStderr: {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );

        let php_decrypted = String::from_utf8(output.stdout).expect("PHP output is not UTF-8");
        assert_eq!(
            php_decrypted, plaintext,
            "Rust ciphertext decrypted in PHP did not match original plaintext"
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
fn test_rust_bcrypt_hashes_verify_in_php() {
    let test_pins = ["1234", "987654", "secret-pin-42"];

    for pin in test_pins {
        let rust_hash = hash_pin(pin, Some(10)).expect("Failed to hash pin in Rust");
        assert!(
            rust_hash.starts_with("$2y$"),
            "Hash should use $2y$ prefix for Laravel"
        );

        // Verify with PHP password_verify
        let php_script = format!(
            r#"
$valid = password_verify('{}', '{}');
echo $valid ? 'VALID' : 'INVALID';
"#,
            pin, rust_hash
        );

        let output = Command::new("php")
            .args(["-r", &php_script])
            .output()
            .expect("Failed to execute php");

        assert!(output.status.success());
        let res = String::from_utf8_lossy(&output.stdout);
        assert_eq!(
            res.trim(),
            "VALID",
            "PHP password_verify rejected Rust-generated bcrypt hash"
        );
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
