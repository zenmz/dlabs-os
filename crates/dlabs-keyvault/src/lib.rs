//! DLabsOS KeyVault Custody Domain Crate (P4.2)
//! Byte-for-byte compatible port of `app/KeyVault`.

pub mod cipher;
pub mod codec;
pub mod envelope;
pub mod error;
pub mod failed_attempts;
pub mod hot_vault;
pub mod kdf;
pub mod machine_id;
pub mod support;
pub mod unlocked_key;

pub use cipher::CipherEnvelope;
pub use codec::EnvelopeCodec;
pub use envelope::*;
pub use error::KeyVaultError;
pub use failed_attempts::{AttemptState, FailedAttemptTracker};
pub use hot_vault::HotKeyVault;
pub use kdf::KdfParams;
pub use machine_id::{MachineIdAdapter, MachineIdResolver, MockMachineId};
pub use support::*;
pub use unlocked_key::UnlockedKey;

/// Passphrase policy matching upstream `App\KeyVault\Console\ValidatesPassphrase`:
/// At least 14 characters or at least 5 whitespace-separated words.
pub fn passphrase_meets_policy(passphrase: &str) -> bool {
    let trimmed = passphrase.trim();
    if trimmed.chars().count() >= 14 {
        return true;
    }
    trimmed.split_whitespace().count() >= 5
}
