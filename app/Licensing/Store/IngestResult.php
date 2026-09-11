<?php

namespace App\Licensing\Store;

final readonly class IngestResult
{
    public function __construct(
        public IngestOutcome $outcome,
        public ?string $eventHash = null,
        public ?string $reason = null,
    ) {}

    public static function valid(string $eventHash): self
    {
        return new self(IngestOutcome::Valid, $eventHash);
    }

    public static function quarantined(string $eventHash, string $reason): self
    {
        return new self(IngestOutcome::Quarantined, $eventHash, $reason);
    }

    public static function duplicate(string $eventHash): self
    {
        return new self(IngestOutcome::Duplicate, $eventHash);
    }

    public static function invalid(string $reason): self
    {
        return new self(IngestOutcome::Invalid, reason: $reason);
    }

    /**
     * @param  self[]  $results
     * @return string[]
     */
    public static function validHashes(array $results): array
    {
        $hashes = [];

        foreach ($results as $result) {
            if ($result->outcome === IngestOutcome::Valid && $result->eventHash !== null) {
                $hashes[] = $result->eventHash;
            }
        }

        return $hashes;
    }
}
