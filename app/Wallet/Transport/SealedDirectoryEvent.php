<?php

namespace App\Wallet\Transport;

/**
 * Event directory yang masih tersegel — apa yang dilihat siapa pun yang
 * menangkap byte-nya di kabel, termasuk peer yang bukan anggota pool.
 *
 * Yang terbaca dari luar hanya: ini event directory, dari issuer ini, untuk
 * objek berjenis ini, pada epoch kunci ini. Siapa membeli apa, siapa memiliki
 * account mana, dan kontak siapa saja — tidak.
 */
final readonly class SealedDirectoryEvent
{
    /** @param  array<string, mixed>  $sealed */
    public function __construct(
        public string $objectType,
        public string $issuerId,
        public array $sealed,
    ) {}

    public function epoch(): int
    {
        return (int) ($this->sealed['epoch'] ?? 0);
    }
}
