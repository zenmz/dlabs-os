<?php

namespace App\Licensing\Runtime\Trial;

/** Hasil evaluasi trial satu produk — nilai murni, tanpa I/O. */
final class TrialEvaluation
{
    public function __construct(
        public readonly TrialState $state,
        public readonly ?int $startedAt,
        public readonly ?int $expiresAt,
        /** Jam mesin lebih mundur dari yang pernah dilihat — dilaporkan, tidak menolak. */
        public readonly bool $clockSuspicious = false,
    ) {}

    public function allowsAccess(): bool
    {
        return $this->state->allowsAccess();
    }

    /** Sisa hari (dibulatkan ke atas) selama trial masih hidup; null kalau tak relevan. */
    public function daysLeft(): ?int
    {
        if (! $this->allowsAccess() || $this->expiresAt === null) {
            return null;
        }

        return (int) ceil(max(0, $this->expiresAt - time()) / 86400);
    }

    public function toArray(): array
    {
        return [
            'state' => $this->state->value,
            'started_at' => $this->startedAt,
            'expires_at' => $this->expiresAt,
            'days_left' => $this->daysLeft(),
            'clock_suspicious' => $this->clockSuspicious,
        ];
    }
}
