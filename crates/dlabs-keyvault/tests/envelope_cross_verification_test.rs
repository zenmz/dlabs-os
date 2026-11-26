#![allow(clippy::unwrap_used, clippy::expect_used)]

use dlabs_keyvault::KdfParams;
use dlabs_keyvault::cipher::CipherEnvelope;
use dlabs_keyvault::codec::EnvelopeCodec;
use dlabs_keyvault::envelope::KeyEnvelope;
use dlabs_licensing::Canonical;
use serde_json::Value;

#[test]
fn test_rust_opens_php_generated_envelope() {
    let fixture_str = include_str!("fixtures/keyvault_vectors.json");
    let vector: Value = serde_json::from_str(fixture_str).expect("Valid JSON fixture");

    let expected_seed = vector["seed"].as_str().unwrap();
    let passphrase = vector["passphrase"].as_str().unwrap();
    let platform_ns = vector["platform_namespace"].as_str().unwrap();
    let machine_id = vector["machine_id"].as_str().unwrap();

    let envelope: KeyEnvelope =
        serde_json::from_value(vector["envelope"].clone()).expect("Deserializable KeyEnvelope");

    // Check AAD canonical serialization matches PHP exactly
    let aad_canonical = Canonical::encode(&envelope.aad_payload()).unwrap();
    assert_eq!(aad_canonical, vector["aad_canonical"].as_str().unwrap());

    // Rust opens PHP envelope
    let decrypted_seed = EnvelopeCodec::open(&envelope, passphrase, platform_ns, machine_id)
        .expect("Rust must decrypt PHP-generated envelope");

    assert_eq!(decrypted_seed, expected_seed);
}

#[test]
fn test_rust_seals_the_recorded_aad_and_round_trips() {
    // The PHP classes that accepted this envelope are gone with the Laravel app (U1.5), so the recording stays the
    // reference: the sealer has to rebuild the same AAD and open what it sealed.
    let fixture_str = include_str!("fixtures/keyvault_vectors.json");
    let vector: Value = serde_json::from_str(fixture_str).expect("Valid JSON fixture");
    let payload = &vector["aad_payload"];
    let seed = vector["seed"].as_str().unwrap();
    let passphrase = vector["passphrase"].as_str().unwrap();
    let platform_ns = vector["platform_namespace"].as_str().unwrap();
    let machine_id = vector["machine_id"].as_str().unwrap();
    let kdf = &payload["kdf"];

    let envelope = EnvelopeCodec::seal(
        payload["key_role"].as_str().unwrap(),
        payload["network_id"].as_str().unwrap(),
        seed,
        passphrase,
        platform_ns,
        machine_id,
        Some(KdfParams::new(
            kdf["salt"].as_str().unwrap().to_string(),
            u32::try_from(kdf["memory_kib"].as_u64().unwrap()).unwrap(),
            u32::try_from(kdf["iterations"].as_u64().unwrap()).unwrap(),
            u32::try_from(kdf["parallelism"].as_u64().unwrap()).unwrap(),
        )),
    )
    .expect("Seal succeeds");

    assert_eq!(
        Canonical::encode(&envelope.aad_payload()).expect("AAD canonicalizes"),
        vector["aad_canonical"].as_str().unwrap(),
        "the sealer must reproduce the authenticated data PHP accepted"
    );
    assert_eq!(
        EnvelopeCodec::open(&envelope, passphrase, platform_ns, machine_id).expect("Rust opens its own envelope"),
        seed
    );
}

#[test]
fn test_envelope_security_guards_and_mutations() {
    let seed_hex = format!("{:0>64}", "1122334455667788");
    let passphrase = "correct horse battery staple long";
    let platform_ns = "darwin";
    let machine_id = "machine-abc-123";

    let envelope = EnvelopeCodec::seal(
        "operational-admin",
        "dlabsos-production-v1",
        &seed_hex,
        passphrase,
        platform_ns,
        machine_id,
        None,
    )
    .expect("Seal succeeds");

    // 1. Wrong passphrase fails
    assert!(EnvelopeCodec::open(&envelope, "wrong passphrase", platform_ns, machine_id).is_err());

    // 2. Wrong machine_id fails
    assert!(EnvelopeCodec::open(&envelope, passphrase, platform_ns, "different-machine").is_err());

    // 3. Wrong platform_namespace fails
    assert!(EnvelopeCodec::open(&envelope, passphrase, "linux", machine_id).is_err());

    // 4. Mutated key_role in AAD fails
    let mut tampered_role = envelope.clone();
    tampered_role.key_role = "reseller".to_string();
    assert!(EnvelopeCodec::open(&tampered_role, passphrase, platform_ns, machine_id).is_err());

    // 5. One-bit ciphertext mutation fails
    let mut tampered_cipher = envelope.clone();
    let mut raw = hex::decode(&tampered_cipher.cipher.ciphertext).unwrap();
    raw[0] ^= 0x01;
    tampered_cipher.cipher = CipherEnvelope::new(tampered_cipher.cipher.nonce, hex::encode(raw));
    assert!(EnvelopeCodec::open(&tampered_cipher, passphrase, platform_ns, machine_id).is_err());

    // 6. Mutated public key in envelope fails
    let mut tampered_pk = envelope.clone();
    tampered_pk.public_key = "a".repeat(64);
    assert!(EnvelopeCodec::open(&tampered_pk, passphrase, platform_ns, machine_id).is_err());
}
