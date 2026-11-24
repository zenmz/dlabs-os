use crate::cipher::{self, CipherEnvelope};
use crate::envelope::KeyEnvelope;
use crate::error::KeyVaultError;
use crate::kdf::KdfParams;
use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use dlabs_licensing::Canonical;
use rand::RngCore;

pub const FORMAT_VERSION: u32 = 1;

/// Argon2id wrapping-key derivation + XChaCha20-Poly1305 AEAD codec matching `App\KeyVault\EnvelopeCodec`.
pub struct EnvelopeCodec;

impl EnvelopeCodec {
    /// Derives 32-byte wrapping key using Argon2id:
    /// password_input = UTF8(passphrase) || 0x00 || UTF8(platform_namespace) || 0x00 || UTF8(machine_id)
    pub fn derive_wrapping_key(
        passphrase: &str,
        platform_namespace: &str,
        machine_id: &str,
        kdf: &KdfParams,
    ) -> Result<[u8; 32], KeyVaultError> {
        let mut password_input = Vec::new();
        password_input.extend_from_slice(passphrase.as_bytes());
        password_input.push(0);
        password_input.extend_from_slice(platform_namespace.as_bytes());
        password_input.push(0);
        password_input.extend_from_slice(machine_id.as_bytes());

        let salt_bytes = hex::decode(&kdf.salt)?;

        let params = Params::new(
            kdf.memory_kib,
            kdf.iterations,
            kdf.parallelism,
            Some(32),
        )
        .map_err(|e| KeyVaultError::Kdf(e.to_string()))?;

        let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
        let mut wrapping_key = [0u8; 32];
        argon2
            .hash_password_into(&password_input, &salt_bytes, &mut wrapping_key)
            .map_err(|e| KeyVaultError::Kdf(e.to_string()))?;

        Ok(wrapping_key)
    }

    /// Seals a 32-byte private key seed into a KeyEnvelope.
    pub fn seal(
        key_role: &str,
        network_id: &str,
        private_key_seed_hex: &str,
        passphrase: &str,
        platform_namespace: &str,
        machine_id: &str,
        kdf: Option<KdfParams>,
    ) -> Result<KeyEnvelope, KeyVaultError> {
        let (public_key_hex, _) = Canonical::keypair_from_seed(private_key_seed_hex)?;
        let kdf_params = kdf.unwrap_or_default();

        let wrapping_key = Self::derive_wrapping_key(
            passphrase,
            platform_namespace,
            machine_id,
            &kdf_params,
        )?;

        let mut nonce_bytes = [0u8; cipher::NONCE_BYTES];
        rand::rng().fill_bytes(&mut nonce_bytes);

        let envelope_for_aad = KeyEnvelope {
            format_version: FORMAT_VERSION,
            key_role: key_role.to_string(),
            network_id: network_id.to_string(),
            public_key: public_key_hex.clone(),
            kdf: kdf_params.clone(),
            cipher: CipherEnvelope::new(hex::encode(nonce_bytes), String::new()),
        };

        let aad_str = Canonical::encode(&envelope_for_aad.aad_payload())?;
        let plaintext_bytes = hex::decode(private_key_seed_hex)?;

        let cipher = XChaCha20Poly1305::new_from_slice(&wrapping_key)
            .map_err(|e| KeyVaultError::Aead(e.to_string()))?;
        let nonce = XNonce::from_slice(&nonce_bytes);
        let payload = Payload {
            msg: &plaintext_bytes,
            aad: aad_str.as_bytes(),
        };

        let ciphertext_bytes = cipher
            .encrypt(nonce, payload)
            .map_err(|e| KeyVaultError::Aead(e.to_string()))?;

        Ok(KeyEnvelope {
            format_version: FORMAT_VERSION,
            key_role: key_role.to_string(),
            network_id: network_id.to_string(),
            public_key: public_key_hex,
            kdf: kdf_params,
            cipher: CipherEnvelope::new(hex::encode(nonce_bytes), hex::encode(ciphertext_bytes)),
        })
    }

    /// Opens a KeyEnvelope, returning the 32-byte private key seed in hex.
    pub fn open(
        envelope: &KeyEnvelope,
        passphrase: &str,
        platform_namespace: &str,
        machine_id: &str,
    ) -> Result<String, KeyVaultError> {
        let wrapping_key = Self::derive_wrapping_key(
            passphrase,
            platform_namespace,
            machine_id,
            &envelope.kdf,
        )?;

        let aad_str = Canonical::encode(&envelope.aad_payload())?;
        let nonce_bytes = hex::decode(&envelope.cipher.nonce)?;
        if nonce_bytes.len() != cipher::NONCE_BYTES {
            return Err(KeyVaultError::DecryptionFailed);
        }

        let ciphertext_bytes = hex::decode(&envelope.cipher.ciphertext)?;

        let cipher = XChaCha20Poly1305::new_from_slice(&wrapping_key)
            .map_err(|e| KeyVaultError::Aead(e.to_string()))?;
        let nonce = XNonce::from_slice(&nonce_bytes);
        let payload = Payload {
            msg: &ciphertext_bytes,
            aad: aad_str.as_bytes(),
        };

        let plaintext_bytes = cipher
            .decrypt(nonce, payload)
            .map_err(|_| KeyVaultError::DecryptionFailed)?;

        let seed_hex = hex::encode(&plaintext_bytes);
        let (derived_public_hex, _) = Canonical::keypair_from_seed(&seed_hex)?;

        if !bool::from(subtle::ConstantTimeEq::ct_eq(
            derived_public_hex.as_bytes(),
            envelope.public_key.as_bytes(),
        )) {
            return Err(KeyVaultError::PublicKeyMismatch);
        }

        Ok(seed_hex)
    }
}
