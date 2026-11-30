# Key protection: envelope, passphrase, root ceremony

Storage, wrapping, backup and ceremonial use of signer/root private keys (`crates/dlabs-keyvault`, `RootShareEnvelope`). The DMarket key model (one store key per node, PIN, `auto_issue_free`): [`10-planning/60-dmarket-single-store-key-and-pin`](../../10-planning/60-dmarket-single-store-key-and-pin.md). Implementation map: [`50-end-to-end-flow.md`](50-end-to-end-flow.md#keyvault-appkeyvault). Key classes: [`10-trust-chain.md`](10-trust-chain.md#key-classes).

## KDF and machine ID

Passphrase wrapping uses Argon2id (`sodium_crypto_pwhash`, `ext-sodium`, no new Composer dependency); HKDF/SHA is not memory-hard and is cheap to brute-force for human passphrases. Parameters: [`README.md`](README.md#default-parameters-v1).

| OS | Machine ID source |
|---|---|
| macOS | `IOPlatformUUID` via `ioreg` (only adapter verified for real) |
| Windows | `MachineGuid`, `HKLM\SOFTWARE\Microsoft\Cryptography` (`reg query`) |
| Linux | `/etc/machine-id` |

Machine ID is not a secret and never enters a ledger, gossip or cert (it is a local wrapping factor, not proof of identity). Normalized (trim, lowercase, exact platform namespace).

## `KeyEnvelope`

```text
KeyEnvelope { format_version: 1,
  key_role: "operational-admin" | "reseller" | "release-signer" | "root-share",
  network_id, public_key,
  kdf:    { algorithm: "argon2id", salt: 16 B random, memory_kib: 65536, iterations: 3, parallelism: 1 },
  cipher: { algorithm: "xchacha20-poly1305", nonce: 24 B random, ciphertext } }

password_input = UTF8(passphrase) || 0x00 || UTF8(platform_namespace) || 0x00 || UTF8(machine_id)
wrapping_key   = Argon2id(password_input, salt, params, 32 bytes)
AAD            = canonical(format_version, key_role, network_id, public_key, kdf params)
ciphertext     = XChaCha20Poly1305(wrapping_key).encrypt(nonce, private_key, AAD)
```

- The plaintext public key identifies the envelope and is re-checked after decrypt.
- Parameters are benchmarked on first run; above is the v1 minimum. Unlock target 250-750 ms.
- Envelopes live in `storage/licensing/` (gitignored, per machine), per cert at e.g. `storage/licensing/keys/operational-signer/{cert_id}.envelope.json` (`CertVaultRole::path()`/`envelopeRole()`).

## Passphrase policy

- At least 14 characters or 5 diceware words; never in config/logs/plaintext keychain.
- Unlocked key only in process memory (`UnlockedKey`); idle lock 15 min (`HotKeyVault`); 5 consecutive failures trigger exponential delay.
- Changing the passphrase rewraps the same key (pubkey/cert unchanged).
- UI offers a test-unlock before an operator starts selling.

## Local signing boundary

- Issuer private keys never reach the browser or PHP in clear; the daemon exposes no `sign(arbitrary_bytes)`, only strict domain operations (`approve_order`, `renew_license`, `migrate_license`, ...) that build their own canonical payload.
- Privileged endpoints use a random bearer token from a strict-permission file, separate from the CORS-facing browser P2P endpoint. Browser -> Laravel -> local signer.
- Each operation logs approval id, order id, payload hash, result hash. High-risk operations (cert revoke, cascade, large top-up) re-ask the passphrase.
- Plugins run same-origin without a security sandbox, so the **issuer device is a privileged workstation**: trusted packages only, patched OS, full-disk encryption, never used to try foreign plugins (mandatory v1 control).

## Backup and device replacement

Machine ID binds the envelope; recovery never bypasses it.

- **Operational/reseller/release signer:** new key on the new machine, root/admin issues a new cert, revoke the old. Old history verifies against the old cert at issue time.
- **Root share** (`RootShareEnvelope`, licensing kit), two tiers:
  - **Tier-1 (routine)** `generate()`/`open()`: machine-bound like a hot key. Used for daily signing (`governance:root:sign-share`, `governance:cert:sign-struct`).
  - **Tier-2 (recovery)** `exportRecovery()`/`importFromRecovery()`: the same seed re-sealed into `{holder}.recovery.json` (`key:root:export-recovery {holder}`) with `recovery_secret` instead of machine_id (portable). Stored sealed and physical; used only when the Tier-1 device is lost. Test root recovery every semester.
- A machine-bound hot-key envelope is never the only root backup.

## Root 2-of-3 ceremony

1. Holders A, B, C each generate a share on their own offline device.
2. Public keys combine into the genesis `RootPolicy`.
3. Governance payload travels by QR/removable file.
4. Each holder verifies the payload hash on a separate screen, then signs.
5. `RootCeremonyAggregator` only merges independent Ed25519 signatures (never holds a private key); "multisig" = M signatures over one payload, not threshold crypto.
6. The threshold envelope spreads to the mesh/build pipeline.

## Operator key distribution (design direction, not implemented)

Operational/reseller keys are generated on the holder's device; the private key never leaves. The holder sends pubkey + identity metadata to the root machine via `ctx.p2p.mailbox` (a DMarketOps package payload, no new Rust semantics); root queues it (accept/reject), fills cert fields, root holders sign; the cert is broadcast. Missing: mailbox payload schema, holder-side UI, root-side queue. Offline CLI signing on separate devices is the next hardening step.

## Upgrade path (post-v1, not blockers)

macOS Keychain/Secure Enclave, Windows CNG/TPM 2.0, FIDO2/PIV, OS keyring for wrapping-key cache, air-gapped signing companion.
