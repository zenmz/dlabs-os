<?php

namespace App\Wallet\Store\Ingest;

/**
 * Hasil satu ingest, beserta alasannya dalam bentuk yang bisa dibaca manusia
 * DAN dicocokkan test.
 *
 * `rules` terisi kalau yang menolak adalah `NodeValidator`: nomor aturannya
 * ikut, supaya asersi test tidak lulus karena aturan yang sama sekali lain
 * (pelajaran F1b — block cacat biasanya melanggar lebih dari satu hal).
 */
final readonly class IngestResult
{
    /** @param  list<int>  $rules */
    public function __construct(
        public IngestOutcome $outcome,
        public ?string $eventHash = null,
        public ?string $reason = null,
        public array $rules = [],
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

    /** @param  list<int>  $rules */
    public static function invalid(string $reason, ?string $eventHash = null, array $rules = []): self
    {
        return new self(IngestOutcome::Invalid, $eventHash, $reason, $rules);
    }

    public function accepted(): bool
    {
        return $this->outcome === IngestOutcome::Valid;
    }
}
