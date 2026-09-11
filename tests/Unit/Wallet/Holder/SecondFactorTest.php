<?php

namespace Tests\Unit\Wallet\Holder;

use App\Support\Canonical;
use App\Wallet\Amount\FineMg;
use App\Wallet\Holder\ChallengeQrPayload;
use App\Wallet\Holder\SecondFactorDevice;
use App\Wallet\Holder\SecondFactorSignature;
use App\Wallet\Ledger\Action;
use App\Wallet\Ledger\Credit;
use App\Wallet\Ledger\CreditRole;
use App\Wallet\Ledger\Debit;
use App\Wallet\Ledger\LedgerTransaction;
use DLabs\DWalletIssuerKit\Issuance\SecondFactorPolicy;
use PHPUnit\Framework\TestCase;

/**
 * Second factor untuk transaksi besar (12-wallet-creation.md).
 *
 * Test terpenting di berkas ini adalah **Device A yang berbohong**: menampilkan
 * ringkasan yang enak dibaca holder sambil membuat challenge untuk transaksi
 * yang sama sekali lain. Kalau bentuk itu lolos, seluruh mekanisme second factor
 * berubah jadi ritual — holder menyetujui apa yang dibacanya, Device B
 * menandatangani apa yang diberikan padanya, dan keduanya benar menurut dirinya
 * sendiri.
 */
class SecondFactorTest extends TestCase
{
    private string $deviceSeed;

    protected function setUp(): void
    {
        parent::setUp();
        $this->deviceSeed = str_pad('5f', 64, '0', STR_PAD_LEFT);
    }

    private function device(string $accountId = 'acct_budi'): SecondFactorDevice
    {
        return new SecondFactorDevice(
            deviceId: 'device_budi_kedua',
            accountId: $accountId,
            publicKey: Canonical::keypairFromSeed($this->deviceSeed)['public_hex'],
            registeredAt: 1_767_312_000,
        );
    }

    private function tx(int $amount = 5_000_000, string $tujuan = 'acct_rani'): LedgerTransaction
    {
        return new LedgerTransaction(
            intentRef: 'intent_0001',
            action: Action::Transfer,
            subjectAccountId: 'acct_budi',
            subjectMemberId: 'member_budi',
            subjectBindingRef: 'binding_budi',
            accountSeq: 3,
            debits: [new Debit('member_budi', 'acct_budi', 'binding_budi', FineMg::of($amount + 2_000))],
            credits: [
                new Credit('member_rani', $tujuan, 'binding_rani', FineMg::of($amount), CreditRole::Recipient),
                new Credit('member_dlabs', 'acct_dlabs', 'binding_dlabs', FineMg::of(2_000), CreditRole::AssetNetworkFee),
            ],
            policyBundleHash: str_repeat('b2', 32),
            acceptedAt: 1_767_400_300,
            issuerSequence: 7,
        );
    }

    private function tandaTangani(ChallengeQrPayload $qr): SecondFactorSignature
    {
        return new SecondFactorSignature(
            deviceId: 'device_budi_kedua',
            challenge: $qr->challenge,
            signature: Canonical::sign($qr->challenge, $this->deviceSeed),
        );
    }

    public function test_ambang_inklusif_transaksi_tepat_di_threshold_tetap_wajib(): void
    {
        $policy = new SecondFactorPolicy(FineMg::of(5_002_000));

        // Ambang eksklusif membuat "tepat di threshold" jadi celah yang bisa
        // dipakai berulang kali.
        $this->assertTrue($policy->required($this->tx()));
        $this->assertFalse((new SecondFactorPolicy(FineMg::of(5_002_001)))->required($this->tx()));
    }

    public function test_alur_jujur_diterima(): void
    {
        // Kontrol pembanding — tanpa ini, penolakan di bawah bisa berarti
        // "menolak segalanya".
        $tx = $this->tx();
        $qr = ChallengeQrPayload::forTransaction($tx, 'nonce-1');

        $this->assertTrue(
            (new SecondFactorPolicy(FineMg::of(1_000)))->verify($tx, 'nonce-1', $qr, $this->tandaTangani($qr), $this->device()),
        );
    }

    public function test_ringkasan_yang_berbohong_ditolak(): void
    {
        $txAsli = $this->tx(100_000_000, 'acct_penyerang');
        $qrJujur = ChallengeQrPayload::forTransaction($txAsli, 'nonce-1');

        // Device A menampilkan "1 gram ke Rani" sambil membuat challenge untuk
        // "100 gram ke penyerang". Signature Device B akan SAH atas challenge
        // itu — yang harus menolak adalah ketidakcocokan ringkasannya.
        $qrBohong = new ChallengeQrPayload(
            intentRef: $txAsli->intentRef,
            challenge: $qrJujur->challenge,
            summaryAmount: FineMg::of(1_000_000),
            summaryDestination: 'acct_rani',
            summaryFee: FineMg::of(2_000),
        );

        $response = $this->tandaTangani($qrBohong);

        $this->assertTrue($response->validFor($this->device()), 'signature-nya memang sah — itulah kenapa signature saja tak cukup');
        $this->assertFalse(
            (new SecondFactorPolicy(FineMg::of(1_000)))->verify($txAsli, 'nonce-1', $qrBohong, $response, $this->device()),
        );
    }

    public function test_challenge_untuk_transaksi_lain_ditolak(): void
    {
        $tx = $this->tx();
        $qrLain = ChallengeQrPayload::forTransaction($this->tx(9_000_000), 'nonce-1');

        $this->assertFalse(
            (new SecondFactorPolicy(FineMg::of(1_000)))->verify($tx, 'nonce-1', $qrLain, $this->tandaTangani($qrLain), $this->device()),
        );
    }

    public function test_nonce_berbeda_membuat_challenge_tak_dapat_dipakai_ulang(): void
    {
        $tx = $this->tx();
        $qr = ChallengeQrPayload::forTransaction($tx, 'nonce-1');

        $this->assertFalse(
            (new SecondFactorPolicy(FineMg::of(1_000)))->verify($tx, 'nonce-2', $qr, $this->tandaTangani($qr), $this->device()),
        );
    }

    public function test_signature_dari_device_yang_tak_terdaftar_ditolak(): void
    {
        $tx = $this->tx();
        $qr = ChallengeQrPayload::forTransaction($tx, 'nonce-1');

        $deviceLain = new SecondFactorDevice(
            deviceId: 'device_budi_kedua',
            accountId: 'acct_budi',
            publicKey: Canonical::keypairFromSeed(str_pad('99', 64, '0', STR_PAD_LEFT))['public_hex'],
            registeredAt: 1_767_312_000,
        );

        $this->assertFalse(
            (new SecondFactorPolicy(FineMg::of(1_000)))->verify($tx, 'nonce-1', $qr, $this->tandaTangani($qr), $deviceLain),
        );
    }

    public function test_device_milik_account_lain_ditolak(): void
    {
        $tx = $this->tx();
        $qr = ChallengeQrPayload::forTransaction($tx, 'nonce-1');

        $this->assertFalse(
            (new SecondFactorPolicy(FineMg::of(1_000)))->verify($tx, 'nonce-1', $qr, $this->tandaTangani($qr), $this->device('acct_orang_lain')),
        );
    }

    public function test_ringkasan_menurunkan_fee_dari_transaksi_bukan_dari_klaim(): void
    {
        $qr = ChallengeQrPayload::forTransaction($this->tx(5_000_000), 'nonce-1');

        $this->assertSame(5_000_000, $qr->summaryAmount->toInt());
        $this->assertSame(2_000, $qr->summaryFee->toInt());
        $this->assertSame('acct_rani', $qr->summaryDestination);
    }
}
