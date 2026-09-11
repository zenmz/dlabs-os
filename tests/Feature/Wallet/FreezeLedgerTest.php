<?php

namespace Tests\Feature\Wallet;

use App\Wallet\Holder\HolderFreezeRequest;
use App\Wallet\Ledger\State\AccountStatus;
use App\Wallet\Store\StateRebuilder;
use DLabs\DWalletIssuerKit\Issuance\FreezeService;
use DLabs\DWalletIssuerKit\Store\Models\IssuedTransaction;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\Feature\Wallet\Concerns\BuildsIssuanceScenario;
use Tests\TestCase;

/**
 * Temuan audit **A1**: freeze semula hanya menulis tabel + directory event, tak
 * pernah masuk ledger — padahal `Action::AccountFreeze` sudah ada dan
 * `LedgerFold` sudah menanganinya sejak F1a.
 *
 * Akibatnya spesifik dan senyap: node yang membangun ulang state dari block
 * **tidak melihat akun itu beku**. Dua sumber kebenaran untuk satu status,
 * dan yang satu tak pernah bicara.
 *
 * Karena itu asersi di berkas ini memeriksa **state hasil rebuild**, bukan baris
 * tabel. "Statusnya frozen" tetap hijau walau penulisan ledger dilepas; "state
 * hasil rebuild ikut frozen" tidak.
 */
class FreezeLedgerTest extends TestCase
{
    use BuildsIssuanceScenario, RefreshDatabase;

    protected function setUp(): void
    {
        parent::setUp();
        $this->bootIssuance();
    }

    private function freeze(string $accountId, string $requestId = 'freezereq_0001'): void
    {
        $request = new HolderFreezeRequest(
            requestId: $requestId,
            accountId: $accountId,
            initiatedBy: HolderFreezeRequest::BY_SPEND_KEY,
            requestedAt: 1_767_400_600,
        );

        (new FreezeService('issuer_a', $this->issuerSeed, policyBundleHash: str_repeat('b2', 32)))
            ->apply($request, $request->signWith($this->bundle->spendSeedHex), null, 1_767_400_600);
    }

    public function test_freeze_terlihat_di_state_hasil_rebuild(): void
    {
        $receipt = $this->registerHappyPath();
        $this->freeze($receipt->accountId);

        $account = (new StateRebuilder)->rebuild('issuer_a')->account($receipt->accountId);

        $this->assertNotNull($account);
        $this->assertSame(AccountStatus::Frozen, $account->status, 'freeze tak sampai ke ledger — node lain takkan melihatnya');
    }

    public function test_freeze_menulis_transaksi_account_freeze_ke_block(): void
    {
        $receipt = $this->registerHappyPath();
        $this->freeze($receipt->accountId);

        $tx = IssuedTransaction::query()->where('action', 'account_freeze')->first();

        $this->assertNotNull($tx, 'tak ada transaksi account_freeze di ledger');
        $this->assertSame($receipt->accountId, $tx->subject_account_id);
        $this->assertSame(1, $tx->account_seq, 'account_seq wajib maju — kalau tidak, freeze bisa di-replay');
    }

    public function test_unfreeze_juga_terlihat_di_state_hasil_rebuild(): void
    {
        $receipt = $this->registerHappyPath();
        $this->freeze($receipt->accountId);

        (new FreezeService('issuer_a', $this->issuerSeed, policyBundleHash: str_repeat('b2', 32)))
            ->lift('freezereq_0001', 1_767_400_900);

        $account = (new StateRebuilder)->rebuild('issuer_a')->account($receipt->accountId);

        $this->assertSame(AccountStatus::Active, $account->status);
        $this->assertSame(2, $account->accountSeq);
    }

    public function test_cache_dan_ledger_tetap_sepakat_sesudah_freeze(): void
    {
        $receipt = $this->registerHappyPath();
        $this->freeze($receipt->accountId);

        // Perbaikan A1 tak boleh menciptakan perbedaan baru antara cache dan
        // ledger — memindahkan satu status ke ledger sambil membiarkan cache
        // tertinggal cuma memindahkan letak masalahnya.
        $this->assertTrue((new StateRebuilder)->cacheAgrees('issuer_a', $receipt->accountId));
    }

    public function test_akun_beku_tak_dapat_didebit_menurut_state_hasil_rebuild(): void
    {
        $receipt = $this->registerHappyPath();
        $this->freeze($receipt->accountId);

        $account = (new StateRebuilder)->rebuild('issuer_a')->account($receipt->accountId);

        // Ini akibat yang sebenarnya dijaga: aturan #6 dan `LedgerFold` sama-sama
        // menolak debit dari akun yang statusnya bukan `active`.
        $this->assertFalse($account->status->canBeDebited());
    }
}
