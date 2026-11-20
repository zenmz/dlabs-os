<?php

namespace App\AgentMesh\Registry;

use App\AgentMesh\RefusalReason;

/** Result of `invoke()` or of a peer request; `pending` means the final result arrives as `AgentResultReceived`. */
final readonly class AgentResult
{
    public const FINAL = ['answered', 'denied', 'unavailable', 'closed', 'done', 'rejected', 'failed'];

    /** @param  array<string, mixed>|null  $result */
    public function __construct(
        public string $status,
        public string $corrId,
        public ?array $result = null,
        public ?RefusalReason $reason = null,
    ) {}

    public static function answered(string $corrId, array $result = []): self
    {
        return new self('answered', $corrId, $result);
    }

    public static function pending(string $corrId): self
    {
        return new self('pending', $corrId);
    }

    public static function unavailable(string $corrId): self
    {
        return new self('unavailable', $corrId);
    }

    public function isFinal(): bool
    {
        return in_array($this->status, self::FINAL, true);
    }
}
