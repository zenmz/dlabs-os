<?php

namespace App\Wallet\Holder;

use App\Support\Canonical;
use App\Wallet\Amount\FineMg;
use App\Wallet\Ledger\LedgerTransaction;

/**
 * Isi QR yang dipindai Device B (12-wallet-creation.md §Second-factor device).
 *
 * Ringkasan (jumlah/tujuan/fee) ada di sini karena **di situlah seluruh guna
 * second factor berada**: holder mencocokkan apa yang tampil di Device B dengan
 * apa yang tampil di Device A sebelum menyetujui. Tanpa ringkasan, holder cuma
 * menandatangani angka acak, dan malware di Device A tinggal mengubah tujuan
 * transfer setelah holder mengira sudah menyetujui isi yang benar.
 *
 * Karena itu {@see self::matchesTransaction()} menurunkan ringkasannya **dari
 * transaksi**, tak pernah menerima angka yang disodorkan Device A begitu saja.
 * Bukan kelas ini yang menampilkan, tapi kelas ini yang menolak dipakai untuk
 * ringkasan yang berbohong.
 */
final readonly class ChallengeQrPayload
{
    public function __construct(
        public string $intentRef,
        public string $challenge,
        public FineMg $summaryAmount,
        public string $summaryDestination,
        public FineMg $summaryFee,
    ) {}

    /**
     * Challenge = hash(canonical(payload transaksi) ‖ nonce). Terikat ke ISI
     * transaksi, bukan ke `intent_ref`-nya saja — kalau cuma ke ref, isi bisa
     * diganti setelah challenge dibuat dan signature Device B tetap cocok.
     */
    public static function forTransaction(LedgerTransaction $tx, string $nonce): self
    {
        $recipient = '';
        $amount = FineMg::zero();
        $fee = FineMg::zero();

        foreach ($tx->credits as $credit) {
            if ($credit->role->value === 'recipient') {
                $recipient = $credit->accountId;
                $amount = $amount->plus($credit->amount);

                continue;
            }

            $fee = $fee->plus($credit->amount);
        }

        return new self(
            intentRef: $tx->intentRef,
            challenge: self::challengeFor($tx, $nonce),
            summaryAmount: $amount,
            summaryDestination: $recipient,
            summaryFee: $fee,
        );
    }

    public static function challengeFor(LedgerTransaction $tx, string $nonce): string
    {
        return Canonical::sha256Hex(Canonical::encode($tx->payload())."\0".$nonce);
    }

    /**
     * Ringkasan yang tampil BENAR-BENAR isi transaksinya, dan challenge-nya
     * benar-benar untuk transaksi itu.
     */
    public function matchesTransaction(LedgerTransaction $tx, string $nonce): bool
    {
        $jujur = self::forTransaction($tx, $nonce);

        return hash_equals($jujur->challenge, $this->challenge)
            && $jujur->intentRef === $this->intentRef
            && $jujur->summaryAmount->equals($this->summaryAmount)
            && $jujur->summaryDestination === $this->summaryDestination
            && $jujur->summaryFee->equals($this->summaryFee);
    }

    /** @return array<string, mixed> */
    public function toArray(): array
    {
        return [
            'intent_ref' => $this->intentRef,
            'challenge' => $this->challenge,
            'summary_amount_fine_mg' => $this->summaryAmount->toInt(),
            'summary_destination' => $this->summaryDestination,
            'summary_fee_fine_mg' => $this->summaryFee->toInt(),
        ];
    }
}
