use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub const ALGORITHM: &str = "argon2id";
pub const DEFAULT_MEMORY_KIB: u32 = 65536;
pub const DEFAULT_ITERATIONS: u32 = 3;
pub const DEFAULT_PARALLELISM: u32 = 1;
pub const SALT_BYTES: usize = 16;

/// Argon2id parameters matching `App\KeyVault\KdfParams`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KdfParams {
    pub algorithm: String,
    pub salt: String,
    pub memory_kib: u32,
    pub iterations: u32,
    pub parallelism: u32,
}

impl Default for KdfParams {
    fn default() -> Self {
        Self::generate()
    }
}

impl KdfParams {
    pub fn new(salt_hex: String, memory_kib: u32, iterations: u32, parallelism: u32) -> Self {
        Self {
            algorithm: ALGORITHM.to_string(),
            salt: salt_hex,
            memory_kib,
            iterations,
            parallelism,
        }
    }

    pub fn generate() -> Self {
        let mut salt = [0u8; SALT_BYTES];
        rand::rng().fill_bytes(&mut salt);
        Self::new(
            hex::encode(salt),
            DEFAULT_MEMORY_KIB,
            DEFAULT_ITERATIONS,
            DEFAULT_PARALLELISM,
        )
    }

    pub fn to_value(&self) -> Value {
        json!({
            "algorithm": self.algorithm,
            "salt": self.salt,
            "memory_kib": self.memory_kib,
            "iterations": self.iterations,
            "parallelism": self.parallelism,
        })
    }
}
