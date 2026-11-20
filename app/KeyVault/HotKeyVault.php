<?php

namespace App\KeyVault;

use App\KeyVault\MachineId\MachineIdAdapter;
use App\KeyVault\Support\AtomicFile;
use RuntimeException;

/** Lifecycle of one hot key: generate/unlock/rewrap + idle-lock; the private key never goes back to disk in plaintext. */
final class HotKeyVault
{
    public const int DEFAULT_IDLE_TIMEOUT_SECONDS = 900;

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
            throw new RuntimeException("Envelope role \"{$this->keyRole}\" already exists at {$this->envelopePath}; use rewrap/rotate instead of generating again.");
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
            throw new RuntimeException("Too many failed attempts; try again in {$delay} seconds.");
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
            throw new RuntimeException('Rewrap produced a different pubkey than before: internal error, envelope NOT written.');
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
            throw new RuntimeException("Envelope role \"{$this->keyRole}\" not found at {$this->envelopePath}.");
        }

        return KeyEnvelope::fromJson($raw);
    }
}
