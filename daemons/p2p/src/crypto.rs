//! Keypair X25519 per node + ECDH (Diffie-Hellman) → ChaCha20-Poly1305 utk enkripsi
//! payload mailbox. Terpisah dari identitas ed25519 (transport iroh & signing).

use std::path::Path;

use anyhow::{Context, Result};
use rand_core::{OsRng, RngCore};
use x25519_dalek::{PublicKey, StaticSecret};

use crate::util::{atomic_write, decode_hex32, set_permissions_0600, to_hex};

pub(crate) fn load_or_create_enc_key(path: &Path) -> Result<StaticSecret> {
    if path.exists() {
        let bytes = std::fs::read(path).with_context(|| format!("baca enc key {path:?}"))?;
        let arr: [u8; 32] = bytes
            .as_slice()
            .try_into()
            .context("enc key harus 32 byte")?;
        set_permissions_0600(path); // rapikan perms file lama (dulu cuma di-set saat create)
        return Ok(StaticSecret::from(arr));
    }
    let secret = StaticSecret::random_from_rng(OsRng);
    atomic_write(path, &secret.to_bytes()).with_context(|| format!("tulis enc key {path:?}"))?;
    set_permissions_0600(path);
    Ok(secret)
}

pub(crate) fn public_hex(secret: &StaticSecret) -> String {
    to_hex(PublicKey::from(secret).as_bytes())
}

/// ECDH: shared secret X25519 antara `my_secret` & pubkey hex peer.
pub(crate) fn derive_shared_key(my_secret: &StaticSecret, their_pubkey_hex: &str) -> Option<[u8; 32]> {
    let bytes = decode_hex32(their_pubkey_hex)?;
    let their_pub = PublicKey::from(bytes);
    Some(*my_secret.diffie_hellman(&their_pub).as_bytes())
}

/// AEAD ChaCha20-Poly1305 dgn shared key ECDH. Nonce acak 12-byte dikirim bersama.
pub(crate) fn encrypt(shared: &[u8; 32], plaintext: &[u8]) -> (Vec<u8>, Vec<u8>) {
    use chacha20poly1305::{aead::Aead, ChaCha20Poly1305, Key, KeyInit, Nonce};
    let cipher = ChaCha20Poly1305::new(Key::from_slice(shared));
    let mut nonce_bytes = [0u8; 12];
    OsRng.fill_bytes(&mut nonce_bytes);
    let ciphertext = cipher
        .encrypt(Nonce::from_slice(&nonce_bytes), plaintext)
        .unwrap_or_default();
    (ciphertext, nonce_bytes.to_vec())
}

/// Dekripsi. `None` bila tag AEAD tak cocok (ciphertext/nonce/key salah atau ditamper).
pub(crate) fn decrypt(shared: &[u8; 32], ciphertext: &[u8], nonce: &[u8]) -> Option<Vec<u8>> {
    use chacha20poly1305::{aead::Aead, ChaCha20Poly1305, Key, KeyInit, Nonce};
    if nonce.len() != 12 {
        return None;
    }
    let cipher = ChaCha20Poly1305::new(Key::from_slice(shared));
    cipher.decrypt(Nonce::from_slice(nonce), ciphertext).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ecdh_roundtrip_encrypt_decrypt() {
        let a = StaticSecret::random_from_rng(OsRng);
        let b = StaticSecret::random_from_rng(OsRng);
        let shared_a = derive_shared_key(&a, &public_hex(&b)).unwrap();
        let shared_b = derive_shared_key(&b, &public_hex(&a)).unwrap();
        assert_eq!(shared_a, shared_b, "ECDH kedua sisi harus sama");

        let (ct, nonce) = encrypt(&shared_a, b"halo");
        assert_eq!(decrypt(&shared_b, &ct, &nonce).unwrap(), b"halo");
    }

    #[test]
    fn decrypt_fails_on_tamper() {
        let a = StaticSecret::random_from_rng(OsRng);
        let b = StaticSecret::random_from_rng(OsRng);
        let shared_a = derive_shared_key(&a, &public_hex(&b)).unwrap();
        let shared_b = derive_shared_key(&b, &public_hex(&a)).unwrap();
        let (mut ct, nonce) = encrypt(&shared_a, b"pesan");
        ct[0] ^= 0xff;
        assert!(decrypt(&shared_b, &ct, &nonce).is_none(), "tamper harus terdeteksi");
    }
}
