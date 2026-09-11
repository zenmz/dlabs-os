<?php

namespace App\Wallet\Ledger;

use App\Support\Canonical;
use App\Wallet\Merkle\MerkleProof;

/**
 * Bukti bahwa satu `LedgerTransaction` benar-benar tercatat di satu block
 * (30-asset-chain-schema.md §Canonical transaction).
 *
 * Kelas ini sengaja **tidak menyentuh state ledger sama sekali** — tidak
 * `LedgerState`, tidak `LedgerFold`, tidak DB. Itu syarat, bukan kerapian:
 * yang dijanjikan ke holder adalah "siapa pun yang punya `block_hash` bisa
 * memverifikasi satu transaksi tanpa akses seluruh isi ledger dan tanpa
 * mempercayai laporan issuer atau tampilan UI". Verifikator yang perlu
 * membuka ledger membatalkan janji itu. Penjaga strukturalnya ada di
 * `tests/Unit/Wallet/Ledger/InclusionProofTest`.
 *
 * Yang TIDAK dibuktikan (residual risk, dinyatakan di dokumen dan diulang di
 * sini supaya tak hilang dalam perjalanan): proof ini membuktikan transaksi ada
 * di block **tertentu**, bukan bahwa block itu bagian dari chain canonical. Itu
 * tetap butuh cek sequence/prev/signature biasa — aturan #3/#4, F1b.
 */
final readonly class TransactionInclusionProof
{
    /** @param  list<array{position: string, hash: string}>  $merklePath */
    public function __construct(
        public string $blockHash,
        public string $txId,
        public array $merklePath,
    ) {}

    /** Bentuk proof untuk transaksi ke-$index di $block. */
    public static function forIndex(PoolBlock $block, int $index): self
    {
        return new self(
            $block->blockHash(),
            $block->transactions[$index]->txId(),
            $block->merkleTree()->proofFor($index),
        );
    }

    /**
     * Verifikasi terhadap header block saja.
     *
     * Perhatikan yang TIDAK diminta: isi block. Yang dibutuhkan cuma
     * `transactions_root` + `block_hash` dari header (~300 byte, sudah luas
     * direplikasi ke operator/auditor) ditambah payload transaksi yang sedang
     * dibuktikan — yang memang sudah dipegang holdernya sendiri.
     *
     * @param  array<string, mixed>  $transactionPayload
     */
    public function verify(string $transactionsRoot, string $blockHash, array $transactionPayload): bool
    {
        if (! hash_equals($this->blockHash, $blockHash)) {
            return false;
        }

        $canonical = Canonical::encode($transactionPayload);

        // `tx_id` yang disodorkan bersama proof tidak dipercaya begitu saja —
        // ia dihitung ulang dari isi. Kalau tidak, proof yang sah untuk
        // transaksi A bisa dilabeli sebagai transaksi B.
        if (! hash_equals($this->txId, Canonical::sha256Hex($canonical))) {
            return false;
        }

        return MerkleProof::verify($canonical, $this->merklePath, $transactionsRoot);
    }
}
