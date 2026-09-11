<?php

namespace DLabs\DMarketLicensingKit\KeyVault;

use DLabs\DMarketLicensingKit\KeyVault\MachineId\MachineIdAdapter;
use DLabs\DMarketLicensingKit\KeyVault\Support\AtomicFile;
use RuntimeException;

/**
 * Lifecycle satu hot-key (operational-admin/reseller/release-signer):
 * generate/unlock/rewrap + idle-lock. Private key HANYA ada sebagai
 * UnlockedKey di memory proses yang memanggil unlock() — tak pernah
 * ditulis balik ke disk plaintext (45-key-protection.md).
 */
final class HotKeyVault
{
    public const int DEFAULT_IDLE_TIMEOUT_SECONDS = 900; // 15 menit

    public function __construct(
        private readonly string $keyRole,
        private readonly string $networkId,
        private readonly string $envelopePath,
        private readonly MachineIdAdapter $machineIdAdapter,
        private readonly FailedAttemptTracker $attempts,
    ) {}

    public function exists(): bool
    {
        return is_file($this->envelopePath);
    }

    public function generate(string $passphrase): KeyEnvelope
    {
        if ($this->exists()) {
            throw new RuntimeException("Envelope role \"{$this->keyRole}\" sudah ada di {$this->envelopePath} — pakai rewrap/rotate, bukan generate ulang.");
        }

        $seedHex = bin2hex(random_bytes(32));

        $envelope = EnvelopeCodec::seal(
            keyRole: $this->keyRole,
            networkId: $this->networkId,
            privateKeySeedHex: $seedHex,
            passphrase: $passphrase,
            platformNamespace: $this->machineIdAdapter->platformNamespace(),
            machineId: $this->machineIdAdapter->current(),
        );

        AtomicFile::write($this->envelopePath, $envelope->toJson());

        return $envelope;
    }

    public function unlock(string $passphrase, int $now): UnlockedKey
    {
        $delay = $this->attempts->delaySecondsRemaining($now);
        if ($delay > 0) {
            throw new RuntimeException("Terlalu banyak percobaan gagal — coba lagi dalam {$delay} detik.");
        }

        $envelope = $this->loadEnvelope();

        try {
            $seedHex = EnvelopeCodec::open(
                $envelope, $passphrase,
                $this->machineIdAdapter->platformNamespace(),
                $this->machineIdAdapter->current(),
            );
        } catch (EnvelopeDecryptionException $e) {
            $this->attempts->recordFailure($now);
            throw $e;
        }

        $this->attempts->recordSuccess();

        return new UnlockedKey($this->keyRole, $envelope->publicKeyHex, $seedHex, $now);
    }

    public function rewrap(string $oldPassphrase, string $newPassphrase, int $now): KeyEnvelope
    {
        $unlocked = $this->unlock($oldPassphrase, $now);

        $rewrapped = EnvelopeCodec::seal(
            keyRole: $this->keyRole,
            networkId: $this->networkId,
            privateKeySeedHex: $unlocked->seedHex(),
            passphrase: $newPassphrase,
            platformNamespace: $this->machineIdAdapter->platformNamespace(),
            machineId: $this->machineIdAdapter->current(),
        );

        if ($rewrapped->publicKeyHex !== $unlocked->publicKeyHex) {
            throw new RuntimeException('Rewrap menghasilkan pubkey berbeda dari sebelumnya — internal error, envelope TIDAK ditulis.');
        }

        AtomicFile::write($this->envelopePath, $rewrapped->toJson());

        return $rewrapped;
    }

    public static function isIdleLocked(int $unlockedAt, int $now, int $timeoutSeconds = self::DEFAULT_IDLE_TIMEOUT_SECONDS): bool
    {
        return ($now - $unlockedAt) >= $timeoutSeconds;
    }

    private function loadEnvelope(): KeyEnvelope
    {
        $raw = AtomicFile::read($this->envelopePath);

        if ($raw === null) {
            throw new RuntimeException("Envelope role \"{$this->keyRole}\" tidak ditemukan di {$this->envelopePath}.");
        }

        return KeyEnvelope::fromJson($raw);
    }
}
