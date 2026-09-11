<?php

namespace App\Marketplace\Search;

use App\Marketplace\Listing\Listing;

/**
 * Jawaban atas satu query: `Listing` UTUH, bukan ringkasan.
 *
 * Ringkasan akan memaksa peminta mempercayai penjawab soal harga/judul; objek utuh
 * membawa tanda tangan penjualnya sendiri, jadi perelay hanya bisa menyembunyikan
 * atau menyelipkan — tak bisa mengarang isi.
 *
 * `answeredBy` selalu penjawab ASLI (tak berubah saat direlay); `hop` naik tiap kali
 * jawaban dipulangkan satu tingkat.
 */
final readonly class SearchAnswer
{
    /** @param  Listing[]  $listings */
    public function __construct(
        public string $queryId,
        public array $listings,
        public string $answeredBy,
        public int $hop = 0,
    ) {}

    /** @param  Listing[]  $listings */
    public function withListings(array $listings): self
    {
        return new self($this->queryId, $listings, $this->answeredBy, $this->hop);
    }

    public function relayed(): self
    {
        return new self($this->queryId, $this->listings, $this->answeredBy, $this->hop + 1);
    }

    public function toArray(): array
    {
        return [
            'query_id' => $this->queryId,
            'answered_by' => $this->answeredBy,
            'hop' => $this->hop,
            'listings' => array_map(fn (Listing $l) => $l->toArray(), $this->listings),
        ];
    }
}
