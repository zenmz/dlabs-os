<?php

namespace App\Licensing\Runtime\Trial;

/** Pure-value trial evaluation for one product. */
final class TrialEvaluation
{
    public function __construct(
        public readonly TrialState $state,
        public readonly ?int $startedAt,
        public readonly ?int $expiresAt,
        /** Machine clock is behind the highest seen; reported, not rejected. */
        public readonly bool $clockSuspicious = false,
    ) {}

    public function allowsAccess(): bool
    {
        return $this->state->allowsAccess();
    }

    /** Days left (rounded up) while the trial is alive; null otherwise. */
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
