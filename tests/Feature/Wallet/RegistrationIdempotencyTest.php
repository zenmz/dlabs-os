<?php

namespace Tests\Feature\Wallet;

use App\Wallet\Store\Models\WalletAccountRecord;
use App\Wallet\Store\Models\WalletBindingRecord;
use DLabs\DWalletIssuerKit\Issuance\IssuanceRejected;
use DLabs\DWalletIssuerKit\Store\Models\RegistrationJournalEntry;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\Feature\Wallet\Concerns\BuildsIssuanceScenario;
use Tests\TestCase;

/**
 * "Retry memakai `request_id` sama; jika issuer sudah memproses request,
 * kembalikan receipt lama" (12-wallet-creation.md §Error dan idempotensi).
 *
 * Yang ditutup di sini bukan kasus langka: retry adalah perilaku **normal** saat
 * jawaban pertama tidak sampai, dan holder tak punya cara membedakan "gagal
 * diproses" dari "berhasil tapi jawabannya hilang". Tanpa idempotensi, tiap
 * kejadian itu menghasilkan account KEDUA atas master key yang sama — dan
 * karena `account_id` diturunkan dari master pubkey, keduanya sah menurut
 * kriptografinya. Tak ada yang error, cuma saldo yang tercecer di dua tempat.
 */
class RegistrationIdempotencyTest extends TestCase
{
    use BuildsIssuanceScenario, RefreshDatabase;

    protected function setUp(): void
    {
        parent::setUp();
        $this->bootIssuance();
    }

    public function test_retry_request_id_sama_mengembalikan_receipt_yang_sama(): void
    {
        $pertama = $this->registerHappyPath('walletreq_0001');
        $kedua = $this->registerHappyPath('walletreq_0001');

        // Dibandingkan lewat content hash, bukan field per field: receipt yang
        // "mirip" tapi beda satu byte adalah receipt lain, dan signature-nya
        // tidak akan cocok.
        $this->assertSame($pertama->contentHash(), $kedua->contentHash());
        $this->assertSame($pertama->accountOpenTxRef, $kedua->accountOpenTxRef);
    }

    public function test_retry_tidak_pernah_membuat_account_kedua(): void
    {
        $this->registerHappyPath('walletreq_0001');
        $this->registerHappyPath('walletreq_0001');
        $this->registerHappyPath('walletreq_0001');

        $this->assertSame(1, WalletAccountRecord::query()->count());
        $this->assertSame(1, WalletBindingRecord::query()->count());
        $this->assertDatabaseCount('dwallet_ledger_transactions', 1);
        $this->assertDatabaseCount('dwallet_registration_journal', 1);
    }

    public function test_jurnal_pending_dari_crash_dilanjutkan_bukan_diduplikasi(): void
    {
        // Keadaan sesudah proses mati SETELAH jurnal commit tapi SEBELUM
        // penerbitan: baris pending ada, binding belum ada.
        $request = $this->request();
        RegistrationJournalEntry::query()->create([
            'request_id' => $request->requestId,
            'account_id' => $request->accountId,
            'member_id' => $request->memberId,
            'status' => RegistrationJournalEntry::STATUS_PENDING,
            'unsigned_payload' => ['request' => $request->payload()],
        ]);

        $receipt = $this->registerHappyPath($request->requestId);

        $this->assertSame($request->accountId, $receipt->accountId);
        $this->assertDatabaseCount('dwallet_registration_journal', 1);
        $this->assertDatabaseHas('dwallet_registration_journal', [
            'request_id' => $request->requestId,
            'status' => RegistrationJournalEntry::STATUS_PUBLISHED,
        ]);
        $this->assertSame(1, WalletAccountRecord::query()->count());
    }

    public function test_request_id_berbeda_untuk_account_yang_sama_ditolak_bukan_diterima_dua_kali(): void
    {
        $this->registerHappyPath('walletreq_0001');

        // `request_id` berbeda bukan izin membuat account kedua — idempotensi
        // menutup retry, bukan pendaftaran ulang.
        try {
            $this->registerHappyPath('walletreq_0002');
            $this->fail('pendaftaran kedua untuk account yang sama seharusnya ditolak');
        } catch (IssuanceRejected $e) {
            $this->assertContains($e->reason, [
                IssuanceRejected::SPEND_KEY_IN_USE,
                IssuanceRejected::ACCOUNT_EXISTS,
            ]);
        }

        $this->assertSame(1, WalletAccountRecord::query()->count());
    }
}
