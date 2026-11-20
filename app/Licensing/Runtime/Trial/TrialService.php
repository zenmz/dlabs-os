<?php

namespace App\Licensing\Runtime\Trial;

use App\KeyVault\MachineId\MachineIdResolver;
use Illuminate\Database\QueryException;
use RuntimeException;

/**
 * Local trial. The MAC is keyed on the machine id (not a hot key) so it can be checked at boot without a passphrase;
 * it stops copying/editing but not deletion. Trial length comes from server config, never the package manifest.
 */
final class TrialService
{
    /** Clock-rollback tolerance before it is flagged suspicious. */
    public const int CLOCK_TOLERANCE_SECONDS = 300;

    /** Upper bound on trial days. */
    public const int MAX_TRIAL_DAYS = 30;

    /** Avoids a write per request; well below the 5 minute clock tolerance. */
    private const int WATERMARK_WRITE_INTERVAL = 60;

    private ?string $machineKey = null;

    /** false = machine id unreadable, so any MAC will mismatch. */
    private bool $machineIdReadable = true;

    /** Trial length in days; 0 = the product offers no trial. */
    public function trialDaysFor(string $productId): int
    {
        $configured = config('licensing.trial_days.'.$productId, config('licensing.trial_days.default', 0));

        return max(0, min(self::MAX_TRIAL_DAYS, (int) $configured));
    }

    /** Starts a trial if offered and none exists; a verifier error must never call this implicitly. */
    public function startIfEligible(string $productId, ?string $nodePubkey = null): TrialEvaluation
    {
        $existing = TrialRecord::find($productId);

        if ($existing !== null) {
            return $this->evaluate($productId);
        }

        $days = $this->trialDaysFor($productId);

        if ($days === 0) {
            return new TrialEvaluation(TrialState::None, null, null);
        }

        $now = time();
        $record = new TrialRecord([
            'product_id' => $productId,
            'node_pubkey' => $nodePubkey,
            'started_at' => $now,
            'expires_at' => $now + ($days * 86400),
            'last_seen_wall_clock' => $now,
        ]);
        $record->mac = $this->macFor($record);

        try {
            $record->save();
        } catch (QueryException) {
            // Lost a concurrent insert race on the primary key; the trial exists, just read it.
            return $this->evaluate($productId);
        }

        return new TrialEvaluation(TrialState::Active, $record->started_at, $record->expires_at);
    }

    public function evaluate(string $productId): TrialEvaluation
    {
        $record = TrialRecord::find($productId);

        if ($record === null) {
            return new TrialEvaluation(TrialState::None, null, null);
        }

        if (! hash_equals($record->mac, $this->macFor($record))) {
            // An unreadable machine id makes any MAC mismatch; do not call that tampering.
            return new TrialEvaluation(
                $this->machineIdReadable ? TrialState::Tampered : TrialState::Unverifiable,
                $record->started_at,
                $record->expires_at,
            );
        }

        $now = time();
        $clockBehind = $now < $record->last_seen_wall_clock - self::CLOCK_TOLERANCE_SECONDS;

        // Use the highest of now and the high-water mark: rolling the clock back gains nothing, and a forward jump cannot lock the trial permanently.
        // Rollback is only reported via `clock_suspicious`.
        $effective = max($now, $record->last_seen_wall_clock);

        if ($effective >= $record->expires_at) {
            return new TrialEvaluation(TrialState::Expired, $record->started_at, $record->expires_at, $clockBehind);
        }

        $this->advanceWatermark($record, $now);

        return new TrialEvaluation(TrialState::Active, $record->started_at, $record->expires_at, $clockBehind);
    }

    private function advanceWatermark(TrialRecord $record, int $now): void
    {
        if ($now - $record->last_seen_wall_clock < self::WATERMARK_WRITE_INTERVAL) {
            return;
        }

        $record->last_seen_wall_clock = $now;
        $record->mac = $this->macFor($record);
        $record->save();
    }

    /** The MAC binds every decision-relevant field, including `last_seen_wall_clock`. */
    private function macFor(TrialRecord $record): string
    {
        $canonical = implode('|', [
            $record->product_id,
            $record->node_pubkey ?? '',
            (int) $record->started_at,
            (int) $record->expires_at,
            (int) $record->last_seen_wall_clock,
        ]);

        return hash_hmac('sha256', $canonical, $this->machineKey());
    }

    private function machineKey(): string
    {
        if ($this->machineKey !== null) {
            return $this->machineKey;
        }

        try {
            $machineId = MachineIdResolver::normalizedId(MachineIdResolver::detect());
        } catch (RuntimeException) {
            // Unknown OS: use a never-matching key so every trial reads as tampered (fail-closed), not an empty shared key.
            $machineId = 'machine-id-undetected:'.bin2hex(random_bytes(16));
            $this->machineIdReadable = false;
        }

        return $this->machineKey = hash('sha256', 'dlabsos.license.trial|'.$machineId);
    }
}
