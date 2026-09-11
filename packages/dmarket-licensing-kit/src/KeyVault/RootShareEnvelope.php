<?php

namespace DLabs\DMarketLicensingKit\KeyVault;

use DLabs\DMarketLicensingKit\KeyVault\MachineId\MachineIdAdapter;
use DLabs\DMarketLicensingKit\KeyVault\Support\AtomicFile;
use RuntimeException;

/**
 * Envelope root share (45-key-protection.md, langkah 1-2 ceremony) — dua
 * tier, sama pola `HotKeyVault` untuk unlock rutin:
 *
 * - Tier-1 (primer, `generate()`/`open()`): machine-bound persis hot-key
 *   biasa (`machineId` dari `MachineIdAdapter`) — dipakai utk SEMUA operasi
 *   sign sehari-hari, holder cukup ingat passphrase.
 * - Tier-2 (recovery, `exportRecovery()`/`importFromRecovery()`): seed yang
 *   SAMA di-seal ulang ke file terpisah dgn `recovery_secret` menggantikan
 *   posisi machine_id (jadi TANPA machine-binding, portable) — backup fisik
 *   tersegel, dipakai HANYA saat device Tier-1 hilang/rusak.
 */
final class RootShareEnvelope
{
    public const string PLATFORM_NAMESPACE = 'root-share';

    public function __construct(
        private readonly string $networkId,
        private readonly string $envelopePath,
        private readonly MachineIdAdapter $machineIdAdapter,
    ) {}

    public function exists(): bool
    {
        return is_file($this->envelopePath);
    }

    public function generate(string $passphrase): KeyEnvelope
    {
        if ($this->exists()) {
            throw new RuntimeException("Root share sudah ada di {$this->envelopePath}.");
        }

        $seedHex = bin2hex(random_bytes(32));

        $envelope = EnvelopeCodec::seal(
            keyRole: KeyEnvelope::ROLE_ROOT_SHARE,
            networkId: $this->networkId,
            privateKeySeedHex: $seedHex,
            passphrase: $passphrase,
            platformNamespace: self::PLATFORM_NAMESPACE,
            machineId: $this->machineIdAdapter->current(),
        );

        AtomicFile::write($this->envelopePath, $envelope->toJson());

        return $envelope;
    }

    public function open(string $passphrase, int $now): UnlockedKey
    {
        $envelope = $this->loadEnvelope($this->envelopePath);
        $seedHex = EnvelopeCodec::open($envelope, $passphrase, self::PLATFORM_NAMESPACE, $this->machineIdAdapter->current());

        return new UnlockedKey(KeyEnvelope::ROLE_ROOT_SHARE, $envelope->publicKeyHex, $seedHex, $now);
    }

    /** Buka Tier-1 (device ini) lalu seal ulang seed yang sama ke `$recoveryPath` sebagai backup portable Tier-2. */
    public function exportRecovery(string $passphrase, string $recoverySecret, string $recoveryPath, int $now): KeyEnvelope
    {
        if (is_file($recoveryPath)) {
            throw new RuntimeException("Recovery copy sudah ada di {$recoveryPath}.");
        }

        $unlocked = $this->open($passphrase, $now);

        $recoveryEnvelope = EnvelopeCodec::seal(
            keyRole: KeyEnvelope::ROLE_ROOT_SHARE,
            networkId: $this->networkId,
            privateKeySeedHex: $unlocked->seedHex(),
            passphrase: $passphrase,
            platformNamespace: self::PLATFORM_NAMESPACE,
            machineId: $recoverySecret,
        );

        AtomicFile::write($recoveryPath, $recoveryEnvelope->toJson());

        return $recoveryEnvelope;
    }

    /**
     * Pulihkan dari backup Tier-2 (`$recoveryPath`, dibuka pakai `$originalPassphrase`
     * + `$recoverySecret`) jadi envelope Tier-1 baru di `$primaryPath`, machine-bound
     * ke `$machineIdAdapter` + `$newPassphrase`.
     */
    public static function importFromRecovery(
        string $recoveryPath,
        string $originalPassphrase,
        string $recoverySecret,
        string $newPassphrase,
        MachineIdAdapter $machineIdAdapter,
        string $networkId,
        string $primaryPath,
    ): KeyEnvelope {
        if (is_file($primaryPath)) {
            throw new RuntimeException("Root share sudah ada di {$primaryPath}.");
        }

        $raw = AtomicFile::read($recoveryPath);
        if ($raw === null) {
            throw new RuntimeException("Recovery copy tidak ditemukan di {$recoveryPath}.");
        }

        $recoveryEnvelope = KeyEnvelope::fromJson($raw);
        $seedHex = EnvelopeCodec::open($recoveryEnvelope, $originalPassphrase, self::PLATFORM_NAMESPACE, $recoverySecret);

        $primaryEnvelope = EnvelopeCodec::seal(
            keyRole: KeyEnvelope::ROLE_ROOT_SHARE,
            networkId: $networkId,
            privateKeySeedHex: $seedHex,
            passphrase: $newPassphrase,
            platformNamespace: self::PLATFORM_NAMESPACE,
            machineId: $machineIdAdapter->current(),
        );

        AtomicFile::write($primaryPath, $primaryEnvelope->toJson());

        return $primaryEnvelope;
    }

    private function loadEnvelope(string $path): KeyEnvelope
    {
        $raw = AtomicFile::read($path);
        if ($raw === null) {
            throw new RuntimeException("Root share tidak ditemukan di {$path}.");
        }

        return KeyEnvelope::fromJson($raw);
    }
}
