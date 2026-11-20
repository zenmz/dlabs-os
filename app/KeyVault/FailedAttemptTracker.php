<?php

namespace App\KeyVault;

use App\KeyVault\Support\AtomicFile;

/** Exponential backoff after 5 consecutive failures; `$now` is always passed in so tests need no sleep(). */
final class FailedAttemptTracker
{
    private const int BACKOFF_THRESHOLD = 5;

    private const int MAX_DELAY_SECONDS = 3600;

    public function __construct(private readonly string $statePath) {}

    /** @return array{count: int, last_attempt_at: int|null} */
    public function state(): array
    {
        $raw = AtomicFile::read($this->statePath);

        if ($raw === null) {
            return ['count' => 0, 'last_attempt_at' => null];
        }

        $decoded = json_decode($raw, true);

        return [
            'count' => $decoded['count'] ?? 0,
            'last_attempt_at' => $decoded['last_attempt_at'] ?? null,
        ];
    }

    public function delaySecondsRemaining(int $now): int
    {
        $state = $this->state();

        if ($state['count'] < self::BACKOFF_THRESHOLD || $state['last_attempt_at'] === null) {
            return 0;
        }

        $delay = min(2 ** ($state['count'] - self::BACKOFF_THRESHOLD + 1), self::MAX_DELAY_SECONDS);
        $elapsed = $now - $state['last_attempt_at'];

        return max(0, $delay - $elapsed);
    }

    public function recordFailure(int $now): void
    {
        $state = $this->state();

        AtomicFile::write($this->statePath, json_encode([
            'count' => $state['count'] + 1,
            'last_attempt_at' => $now,
        ]));
    }

    public function recordSuccess(): void
    {
        AtomicFile::write($this->statePath, json_encode(['count' => 0, 'last_attempt_at' => null]));
    }
}
