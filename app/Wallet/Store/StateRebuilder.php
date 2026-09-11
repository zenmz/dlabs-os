<?php

namespace App\Wallet\Store;

use App\Wallet\Ledger\Fork\CanonicalView;
use App\Wallet\Ledger\LedgerFold;
use App\Wallet\Ledger\RejectedTransaction;
use App\Wallet\Ledger\State\LedgerState;
use App\Wallet\Store\Models\WalletAccountRecord;

/**
 * Membangun ulang `LedgerState` dari block yang tersimpan.
 *
 * **Kenapa ini ada, dan kenapa ia harus dipakai di jalur baca sungguhan.**
 * `WalletAccountRecord` sudah lama membawa docblock "cache materialized, bukan
 * sumber kebenaran, dapat dibangun ulang kapan saja" — tapi sampai kelas ini
 * ada, tak satu pun kode pernah membangunnya ulang. Klaim yang tak punya jalur
 * kode adalah komentar, bukan invariant: satu penulisan cache yang meleset jadi
 * permanen dan tak dapat dibedakan dari saldo yang sah, karena tak ada apa pun
 * untuk membandingkannya.
 *
 * Karena itu jalur baca saldo memakai HASIL REBUILD, bukan baris cache. Cache
 * tetap ada untuk daftar/indeks, dan {@see self::cacheAgrees()} yang menyatakan
 * apakah keduanya masih sepakat — perbedaannya jadi temuan, bukan diam.
 *
 * **Dari mana block-nya datang bukan urusan kelas ini** (F3). Penerbit melipat
 * chain-nya sendiri, replika melipat cabang canonical dari apa yang ia dengar,
 * dan yang membedakan keduanya adalah sikap terhadap fork — lihat
 * {@see LedgerBlockSource}. Default-nya tetap chain sendiri, supaya pemanggil
 * lama tidak berubah artinya diam-diam.
 */
final class StateRebuilder
{
    private LedgerBlockSource $source;

    public function __construct(?LedgerBlockSource $source = null)
    {
        $this->source = $source ?? new IssuedChainSource;
    }

    /**
     * Pandangan canonical beserta ALASAN ia berhenti di situ — dipakai jalur
     * baca untuk tahu apakah angkanya boleh dipercaya sebagai mutakhir. Fork
     * dan gap bukan galat yang dilempar melainkan keadaan yang dilaporkan;
     * yang dilempar justru transaksi yang melanggar aturan lipat.
     */
    public function canonicalView(string $issuerId): CanonicalView
    {
        return $this->source->canonicalView($issuerId);
    }

    /**
     * @param  string  $issuerId  chain milik issuer mana yang dilipat
     *
     * @throws RejectedTransaction
     */
    public function rebuild(string $issuerId): LedgerState
    {
        return LedgerFold::foldBlocks($this->source->canonicalView($issuerId)->blocks);
    }

    /**
     * Cache dan hasil rebuild masih sepakat untuk sebuah account.
     *
     * Membandingkan tiga angka sekaligus (kredit, debit, lock), bukan cuma
     * saldo turunannya: dua state bisa punya `available` yang sama dari kredit
     * dan debit yang berbeda, dan perbedaan itu berarti salah satunya salah.
     */
    public function cacheAgrees(string $issuerId, string $accountId): bool
    {
        $rebuilt = $this->rebuild($issuerId)->account($accountId);
        $cached = WalletAccountRecord::query()->find($accountId);

        if ($rebuilt === null || $cached === null) {
            return $rebuilt === null && $cached === null;
        }

        return $rebuilt->totalCredits->toInt() === $cached->total_credits_fine_mg
            && $rebuilt->totalDebits->toInt() === $cached->total_debits_fine_mg
            && $rebuilt->activeLocks->toInt() === $cached->active_locks_fine_mg
            && $rebuilt->accountSeq === $cached->account_seq
            && $rebuilt->status->value === $cached->status;
    }
}
