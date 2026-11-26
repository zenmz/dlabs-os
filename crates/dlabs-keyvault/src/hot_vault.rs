use crate::codec::EnvelopeCodec;
use crate::envelope::KeyEnvelope;
use crate::error::KeyVaultError;
use crate::failed_attempts::FailedAttemptTracker;
use crate::machine_id::MachineIdAdapter;
use crate::unlocked_key::UnlockedKey;
use rand::RngCore;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const DEFAULT_IDLE_TIMEOUT_SECONDS: i64 = 900;

/// Lifecycle manager for one hot key matching `App\KeyVault\HotKeyVault`.
pub struct HotKeyVault {
    key_role: String,
    network_id: String,
    envelope_path: PathBuf,
    machine_id_adapter: Arc<dyn MachineIdAdapter>,
    attempts: FailedAttemptTracker,
}

impl HotKeyVault {
    pub fn new(
        key_role: impl Into<String>,
        network_id: impl Into<String>,
        envelope_path: impl Into<PathBuf>,
        machine_id_adapter: Arc<dyn MachineIdAdapter>,
        attempts: FailedAttemptTracker,
    ) -> Self {
        Self {
            key_role: key_role.into(),
            network_id: network_id.into(),
            envelope_path: envelope_path.into(),
            machine_id_adapter,
            attempts,
        }
    }

    pub fn envelope_path(&self) -> &Path {
        &self.envelope_path
    }

    pub fn key_role(&self) -> &str {
        &self.key_role
    }

    pub fn network_id(&self) -> &str {
        &self.network_id
    }

    pub fn exists(&self) -> bool {
        self.envelope_path.exists()
    }

    pub fn generate(&self, passphrase: &str) -> Result<KeyEnvelope, KeyVaultError> {
        self.generate_or_replace(passphrase, false)
    }

    /// Generates a new hot key and writes its sealed envelope atomically via a temporary file.
    /// When `force` is true, replaces an existing envelope only after sealing succeeds and resets failed attempts.
    pub fn generate_or_replace(
        &self,
        passphrase: &str,
        force: bool,
    ) -> Result<KeyEnvelope, KeyVaultError> {
        if !force && self.exists() {
            return Err(KeyVaultError::Vault(format!(
                "Envelope role \"{}\" already exists at {:?}; use rewrap/rotate instead of generating again.",
                self.key_role, self.envelope_path
            )));
        }

        let mut seed = [0u8; 32];
        rand::rng().fill_bytes(&mut seed);
        let seed_hex = hex::encode(seed);

        let machine_id = self.machine_id_adapter.current()?;
        let platform_ns = self.machine_id_adapter.platform_namespace();

        let envelope = EnvelopeCodec::seal(
            &self.key_role,
            &self.network_id,
            &seed_hex,
            passphrase,
            platform_ns,
            &machine_id,
            None,
        )?;

        self.save_envelope(&envelope)?;
        self.attempts.record_success()?;
        Ok(envelope)
    }

    pub fn unlock(&self, passphrase: &str, now: i64) -> Result<UnlockedKey, KeyVaultError> {
        let delay = self.attempts.delay_seconds_remaining(now);
        if delay > 0 {
            return Err(KeyVaultError::Vault(format!(
                "Too many failed attempts; try again in {} seconds.",
                delay
            )));
        }

        let envelope = self.load_envelope()?;
        let machine_id = self.machine_id_adapter.current()?;
        let platform_ns = self.machine_id_adapter.platform_namespace();

        let seed_hex = match EnvelopeCodec::open(&envelope, passphrase, platform_ns, &machine_id) {
            Ok(seed) => seed,
            Err(e) => {
                let _ = self.attempts.record_failure(now);
                return Err(e);
            }
        };

        let _ = self.attempts.record_success();
        Ok(UnlockedKey::new(
            self.key_role.clone(),
            envelope.public_key,
            seed_hex,
            now,
        ))
    }

    pub fn rewrap(
        &self,
        old_passphrase: &str,
        new_passphrase: &str,
        now: i64,
    ) -> Result<KeyEnvelope, KeyVaultError> {
        let unlocked = self.unlock(old_passphrase, now)?;

        let machine_id = self.machine_id_adapter.current()?;
        let platform_ns = self.machine_id_adapter.platform_namespace();

        let rewrapped = EnvelopeCodec::seal(
            &self.key_role,
            &self.network_id,
            unlocked.seed_hex(),
            new_passphrase,
            platform_ns,
            &machine_id,
            None,
        )?;

        if rewrapped.public_key != unlocked.public_key_hex {
            return Err(KeyVaultError::Vault(
                "Rewrap produced a different pubkey than before: internal error, envelope NOT written."
                    .to_string(),
            ));
        }

        self.save_envelope(&rewrapped)?;
        Ok(rewrapped)
    }

    pub fn is_idle_locked(
        unlocked_at: i64,
        now: i64,
        timeout_seconds: Option<i64>,
    ) -> bool {
        let timeout = timeout_seconds.unwrap_or(DEFAULT_IDLE_TIMEOUT_SECONDS);
        (now - unlocked_at) >= timeout
    }

    pub fn load_envelope(&self) -> Result<KeyEnvelope, KeyVaultError> {
        let raw = fs::read_to_string(&self.envelope_path)?;
        KeyEnvelope::from_json(&raw).map_err(KeyVaultError::Serialization)
    }

    fn save_envelope(&self, envelope: &KeyEnvelope) -> Result<(), KeyVaultError> {
        if let Some(parent) = self.envelope_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json_str = envelope.to_json()?;
        let nonce: u64 = rand::random();
        let tmp_path = self.envelope_path.with_extension(format!("tmp.{nonce:016x}"));
        if let Err(err) = fs::write(&tmp_path, &json_str) {
            let _ = fs::remove_file(&tmp_path);
            return Err(err.into());
        }
        if let Err(err) = fs::rename(&tmp_path, &self.envelope_path) {
            let _ = fs::remove_file(&tmp_path);
            return Err(err.into());
        }
        Ok(())
    }
}
