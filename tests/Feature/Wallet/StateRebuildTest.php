<?php

namespace Tests\Feature\Wallet;

use App\Wallet\Store\Models\WalletAccountRecord;
use App\Wallet\Store\StateRebuilder;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\Feature\Wallet\Concerns\BuildsIssuanceScenario;
use Tests\TestCase;

/**
 * Temuan audit **A2**: `WalletAccountRecord` sejak awal membawa docblock "cache
 * materialized, bukan sumber kebenaran, dapat dibangun ulang kapan saja" — tapi
 * sampai `StateRebuilder` ada, **tak satu pun kode pernah membangunnya ulang**.
 *
 * Klaim yang tak punya jalur kode adalah komentar, bukan invariant. Selama tak
 * ada yang membandingkan, satu penulisan cache yang meleset jadi permanen dan
 * tak dapat dibedakan dari saldo yang sah — persis kelas cacat yang tak
 * menimbulkan error di mana pun.
 */
class StateRebuildTest extends TestCase
{
    use BuildsIssuanceScenario, RefreshDatabase;

    protected function setUp(): void
    {
        parent::setUp();
        $this->bootIssuance();
    }

    public function test_state_dapat_dibangun_ulang_dari_block_yang_tersimpan(): void
    {
        $receipt = $this->registerHappyPath();

        $state = (new StateRebuilder)->rebuild('issuer_a');
        $account = $state->account($receipt->accountId);

        $this->assertNotNull($account, 'account tak muncul di state hasil rebuild');
        $this->assertSame(0, $account->accountSeq);
        $this->assertTrue($account->available()->isZero());
    }

    public function test_rebuild_dua_kali_menghasilkan_root_yang_identik(): void
    {
        $this->registerHappyPath();
        $rebuilder = new StateRebuilder;

        // Determinisme rebuild adalah syarat sebelum ia berguna sebagai
        // pembanding: pembanding yang hasilnya berbeda tiap kali dipanggil tak
        // bisa membedakan cache yang rusak dari dirinya sendiri.
        $this->assertSame(
            $rebuilder->rebuild('issuer_a')->accountStateRoot(),
            $rebuilder->rebuild('issuer_a')->accountStateRoot(),
        );
    }

    public function test_cache_dan_rebuild_sepakat_setelah_penerbitan(): void
    {
        $receipt = $this->registerHappyPath();

        $this->assertTrue((new StateRebuilder)->cacheAgrees('issuer_a', $receipt->accountId));
    }

    public function test_cache_yang_dirusak_ketahuan_saat_dibandingkan(): void
    {
        $receipt = $this->registerHappyPath();

        // Inilah yang selama ini mustahil terdeteksi: baris cache diubah, tak
        // ada error, tak ada signature yang gagal, dan angkanya terlihat wajar.
        WalletAccountRecord::query()->whereKey($receipt->accountId)->update([
            'total_credits_fine_mg' => 999_000_000,
        ]);

        $this->assertFalse((new StateRebuilder)->cacheAgrees('issuer_a', $receipt->accountId));
    }

    public function test_account_yang_hanya_ada_di_cache_ketahuan(): void
    {
        $this->registerHappyPath();

        WalletAccountRecord::query()->create([
            'account_id' => str_repeat('ff', 32),
            'pool_id' => $this->poolId,
            'member_id' => $this->memberId,
            'status' => 'active',
            'account_seq' => 0,
        ]);

        // Account hantu: ada di cache, tak pernah ada di satu block pun.
        $this->assertFalse((new StateRebuilder)->cacheAgrees('issuer_a', str_repeat('ff', 32)));
    }
}
