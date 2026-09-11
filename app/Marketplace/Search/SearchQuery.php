<?php

namespace App\Marketplace\Search;

/**
 * Satu permintaan pencarian yang berjalan di mailbox.
 *
 * **Sengaja TIDAK ditandatangani domain.** Mailbox kernel sudah menandatangani &
 * mengenkripsi tiap hop, jadi tanda tangan tambahan tak menambah bukti apa pun —
 * yang ia tambahkan justru kerugian: identitas peminta jadi ikut menempel di query
 * sampai hop terakhir, padahal reverse-path relay ada supaya peminta TIDAK terbuka
 * ke peer jauh.
 *
 * `replyTo` adalah alamat balasan **hop berikutnya**, bukan peminta asal: saat
 * meneruskan, perelay menuliskan dirinya sendiri di sana.
 */
final readonly class SearchQuery
{
    public function __construct(
        public string $queryId,
        public string $terms,
        public ?string $category,
        public int $ttl,
        public int $issuedAt,
        public string $replyTo,
    ) {}

    public function forwarded(string $newReplyTo): self
    {
        return new self($this->queryId, $this->terms, $this->category, $this->ttl - 1, $this->issuedAt, $newReplyTo);
    }

    public function toArray(): array
    {
        return [
            'query_id' => $this->queryId,
            'terms' => $this->terms,
            'category' => $this->category,
            'ttl' => $this->ttl,
            'issued_at' => $this->issuedAt,
            'reply_to' => $this->replyTo,
        ];
    }

    public static function fromArray(array $data): self
    {
        return new self(
            queryId: (string) $data['query_id'],
            terms: (string) $data['terms'],
            category: isset($data['category']) ? (string) $data['category'] : null,
            ttl: (int) $data['ttl'],
            issuedAt: (int) $data['issued_at'],
            replyTo: (string) $data['reply_to'],
        );
    }
}
