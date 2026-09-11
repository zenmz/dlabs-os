<?php

namespace DLabs\DWalletIssuerKit\Issuance;

use App\Wallet\Amount\FineMg;
use App\Wallet\Holder\ChallengeQrPayload;
use App\Wallet\Holder\SecondFactorDevice;
use App\Wallet\Holder\SecondFactorSignature;
use App\Wallet\Ledger\LedgerTransaction;

/**
 * Ambang wajib second factor (12-wallet-creation.md §Second-factor device).
 *
 * Yang ditutup di sini celah yang sudah diakui di threat model: *malware pada
 * device yang sudah unlocked masih dapat meminta signature di bawah limit*. App
 * unlock dan enkripsi bundle sama-sama tidak menutupnya, karena keduanya
 * melindungi **akses**, bukan **niat** — dan malware bekerja setelah akses sah
 * diberikan.
 */
final class SecondFactorPolicy
{
    public function __construct(private readonly FineMg $threshold) {}

    public function required(LedgerTransaction $tx): bool
    {
        // `atLeast`, bukan `greaterThan`: transaksi yang PERSIS di ambang ikut
        // wajib. Ambang eksklusif membuat "tepat di threshold" jadi celah yang
        // bisa dipakai berulang kali.
        return $tx->grossValue()->atLeast($this->threshold);
    }

    /**
     * Sah hanya kalau KETIGA hal benar sekaligus:
     * 1. signature Device B valid atas challenge, terhadap pubkey device yang
     *    terdaftar;
     * 2. challenge itu benar-benar challenge untuk transaksi ini;
     * 3. **ringkasan yang ditampilkan cocok isi transaksi**.
     *
     * Poin ketiga yang paling mudah dilewat dan justru pokoknya. Tanpa itu,
     * Device A bisa menampilkan "kirim 1 gram ke Rani" sambil membuat challenge
     * untuk "kirim 100 gram ke penyerang": holder menyetujui apa yang dibacanya,
     * Device B menandatangani apa yang diberikan padanya, dan keduanya benar
     * menurut dirinya sendiri.
     */
    public function verify(
        LedgerTransaction $tx,
        string $nonce,
        ChallengeQrPayload $shown,
        SecondFactorSignature $response,
        SecondFactorDevice $device,
    ): bool {
        if (! $shown->matchesTransaction($tx, $nonce)) {
            return false;
        }

        if (! hash_equals($shown->challenge, $response->challenge)) {
            return false;
        }

        if ($device->accountId !== $tx->subjectAccountId) {
            return false;
        }

        return $response->validFor($device);
    }
}
