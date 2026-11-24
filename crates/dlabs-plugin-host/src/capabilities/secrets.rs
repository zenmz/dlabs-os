use dlabs_crypt::Encrypter;

/// Encrypt plaintext using Laravel-compatible AES-256-CBC envelope encryption.
pub fn secrets_encrypt(encrypter: &Encrypter, plain: &str) -> Result<String, String> {
    encrypter.encrypt_string(plain).map_err(|e| e.to_string())
}

/// Decrypt ciphertext using Laravel-compatible AES-256-CBC envelope encryption.
pub fn secrets_decrypt(encrypter: &Encrypter, encrypted: &str) -> Result<String, String> {
    encrypter
        .decrypt_string(encrypted)
        .map_err(|e| e.to_string())
}
