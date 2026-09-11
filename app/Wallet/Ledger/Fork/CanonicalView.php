<?php

namespace App\Wallet\Ledger\Fork;

use App\Wallet\Ledger\PoolBlock;

/**
 * Hasil fork-choice: prefix chain yang **tak ambigu**, plus alasan kenapa ia
 * berhenti di situ.
 *
 * Perhatikan bahwa "berhenti" itu informasi kelas satu di sini, bukan efek
 * samping. Node yang cuma mengembalikan daftar block akan terlihat sehat saat
 * ia sebenarnya sedang menatap dua cabang yang saling bertentangan — dan saldo
 * yang dihitung dari salah satunya akan tampak sama meyakinkannya dengan saldo
 * yang benar.
 */
final readonly class CanonicalView
{
    public const string STOP_HEAD = 'head';

    public const string STOP_FORK = 'fork';

    public const string STOP_GAP = 'gap';

    public const string STOP_BROKEN_LINK = 'broken_link';

    /**
     * @param  list<PoolBlock>  $blocks  prefix yang tak ambigu, terurut (epoch, sequence)
     * @param  array<string, list<string>>  $forkBranches  "epoch:sequence" → block_hash tiap cabang
     */
    public function __construct(
        public array $blocks,
        public string $stopReason,
        public ?int $stoppedAtSequence = null,
        public array $forkBranches = [],
    ) {}

    public function isForked(): bool
    {
        return $this->stopReason === self::STOP_FORK;
    }

    /** Prefix ini lengkap sampai ujung yang kita ketahui — tak ada yang menggantung. */
    public function isComplete(): bool
    {
        return $this->stopReason === self::STOP_HEAD;
    }

    public function head(): ?PoolBlock
    {
        return $this->blocks === [] ? null : $this->blocks[count($this->blocks) - 1];
    }
}
