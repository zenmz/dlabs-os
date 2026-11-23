//! Laravel-compatible cryptography for DLabsOS:
//! - AES-256-CBC envelope encryption with HMAC-SHA256 authentication (matches `Crypt::encryptString`)
//! - Previous keys decryption fallback support (`APP_PREVIOUS_KEYS`)
//! - Legacy PHP serialized scalar decoding
//! - Bcrypt PIN hashing and verification (`Hash::make` / `Hash::check`)

pub mod bcrypt;
pub mod encrypter;
pub mod error;

pub use bcrypt::{hash_pin, verify_pin};
pub use encrypter::{Encrypter, Key};
pub use error::CryptoError;
