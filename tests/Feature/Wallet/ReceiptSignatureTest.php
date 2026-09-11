<?php

namespace Tests\Feature\Wallet;

use DLabs\DWalletIssuerKit\Issuance\IssuanceRejected;
use DLabs\DWalletIssuerKit\Store\Models\RegistrationJournalEntry;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\Feature\Wallet\Concerns\BuildsIssuanceScenario;
use Tests\TestCase;

/**
 * Utang audit **A5**: `receipt_signature` ditulis di jurnal tapi **tak pernah
 * diverifikasi** saat receipt dibaca kembali.
 *
 * Akibatnya spesifik dan senyap: satu baris jurnal yang diubah membuat retry
 * registrasi yang wajar mengembalikan bukti aktivasi untuk account yang bukan
 * miliknya — tanpa satu pun lapisan menyalak. Signature yang tak pernah
 * diperiksa bukan perlindungan, ia hiasan.
 */
class ReceiptSignatureTest extends TestCase
{
    use BuildsIssuanceScenario, RefreshDatabase;

    protected function setUp(): void
    {
        parent::setUp();
        $this->bootIssuance();
    }

    public function test_retry_mengembalikan_receipt_lama_yang_signature_nya_cocok(): void
    {
        $pertama = $this->registerHappyPath();
        $ulang = $this->registerHappyPath();

        // Kontrol: tanpa test ini, "melempar saat dirusak" bisa saja lulus
        // karena jalur retry-nya memang selalu melempar.
        $this->assertSame($pertama->accountId, $ulang->accountId);
        $this->assertSame($pertama->contentHash(), $ulang->contentHash());
    }

    public function test_baris_jurnal_yang_diubah_melempar_bukan_menghasilkan_receipt_palsu(): void
    {
        $receipt = $this->registerHappyPath();

        $entry = RegistrationJournalEntry::query()->findOrFail($receipt->requestId);
        $payload = $entry->receipt;

        // Satu field diubah — persis bentuk serangan yang sebelumnya lolos:
        // signature-nya tetap yang lama dan tak ada yang membandingkannya.
        $payload['account_id'] = str_repeat('ff', 32);
        $entry->update(['receipt' => $payload]);

        $this->expectException(IssuanceRejected::class);

        try {
            $this->registerHappyPath();
        } catch (IssuanceRejected $e) {
            $this->assertSame(IssuanceRejected::RECEIPT_SIGNATURE_INVALID, $e->reason);

            throw $e;
        }
    }

    public function test_signature_yang_dihapus_juga_ditolak(): void
    {
        $receipt = $this->registerHappyPath();

        RegistrationJournalEntry::query()->whereKey($receipt->requestId)->update(['receipt_signature' => null]);

        // Null bukan "belum sempat ditandatangani" pada baris yang sudah
        // `published`: ia berarti bukti aktivasinya tak dapat dipertanggungjawabkan.
        $this->expectException(IssuanceRejected::class);

        $this->registerHappyPath();
    }
}
