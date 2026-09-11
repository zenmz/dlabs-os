<?php

namespace Tests\Feature\Wallet;

use App\Wallet\Holder\HolderFreezeRequest;
use App\Wallet\Holder\HolderNoticeChannel;
use App\Wallet\Store\Models\FreezeRequestRecord;
use App\Wallet\Store\Models\NoticeChannelRecord;
use App\Wallet\Store\Models\WalletAccountRecord;
use DLabs\DWalletIssuerKit\Issuance\FreezeService;
use Illuminate\Foundation\Testing\RefreshDatabase;
use RuntimeException;
use Tests\Feature\Wallet\Concerns\BuildsIssuanceScenario;
use Tests\TestCase;

/**
 * Freeze self-service (32-wallet-mechanism.md §Self-service freeze).
 *
 * Yang paling penting di sini bukan bahwa freeze berhasil, melainkan bahwa
 * **freeze sepihak guardian ditolak saat account tak punya `HolderNoticeChannel`
 * terdaftar**. Kanal notice opt-in di v1; tanpa penjaga ini, kewajiban "beri
 * tahu holder" bersandar pada objek yang boleh tak eksis — dan yang tersisa
 * adalah orang lain yang bisa membekukan wallet seseorang tanpa satu pun jalur
 * untuk memberitahunya.
 */
class FreezeTest extends TestCase
{
    use BuildsIssuanceScenario, RefreshDatabase;

    protected function setUp(): void
    {
        parent::setUp();
        $this->bootIssuance();
    }

    private function daftarkanNoticeChannel(string $accountId): void
    {
        $channel = new HolderNoticeChannel(
            channelId: 'noticechannel_1',
            accountId: $accountId,
            channelType: HolderNoticeChannel::TYPE_PUSH_SECOND_FACTOR,
            destinationRef: 'device_budi_kedua',
            registeredAt: 1_767_400_500,
        );

        NoticeChannelRecord::query()->create([
            'channel_id' => $channel->channelId,
            'account_id' => $channel->accountId,
            'channel_type' => $channel->channelType,
            'destination_ref' => $channel->destinationRef,
            'registered_at' => $channel->registeredAt,
            'registration_signature' => $channel->signWith($this->bundle->spendSeedHex),
        ]);
    }

    private function permintaanGuardian(string $accountId, string $guardianId = 'member_guardian_0'): HolderFreezeRequest
    {
        return new HolderFreezeRequest(
            requestId: 'freezereq_0001',
            accountId: $accountId,
            initiatedBy: HolderFreezeRequest::BY_GUARDIAN,
            requestedAt: 1_767_400_600,
            guardianMemberId: $guardianId,
            reason: 'aktivitas mencurigakan',
        );
    }

    private function guardianSeed(int $index): string
    {
        return str_pad(dechex(600 + $index), 64, '0', STR_PAD_LEFT);
    }

    public function test_freeze_oleh_holder_sendiri_diterima_tanpa_notice_channel(): void
    {
        // Kontrol pembanding: holder membekukan wallet-nya sendiri tak butuh
        // kanal notice — ia sudah tahu, dialah yang melakukannya.
        $receipt = $this->registerHappyPath();

        $request = new HolderFreezeRequest(
            requestId: 'freezereq_holder',
            accountId: $receipt->accountId,
            initiatedBy: HolderFreezeRequest::BY_SPEND_KEY,
            requestedAt: 1_767_400_600,
        );

        (new FreezeService)->apply($request, $request->signWith($this->bundle->spendSeedHex), null, 1_767_400_600);

        $this->assertSame('frozen', WalletAccountRecord::query()->findOrFail($receipt->accountId)->status);
    }

    public function test_freeze_guardian_ditolak_tanpa_notice_channel(): void
    {
        $receipt = $this->registerHappyPath();
        $request = $this->permintaanGuardian($receipt->accountId);

        try {
            (new FreezeService)->apply(
                $request,
                $request->signWith($this->guardianSeed(0)),
                $this->recoveryPolicy(),
                1_767_400_600,
            );
            $this->fail('freeze guardian tanpa notice channel seharusnya ditolak');
        } catch (RuntimeException $e) {
            $this->assertStringContainsString('HolderNoticeChannel', $e->getMessage());
        }

        $this->assertSame('active', WalletAccountRecord::query()->findOrFail($receipt->accountId)->status);
        $this->assertDatabaseCount('dwallet_freeze_requests', 0);
    }

    public function test_freeze_guardian_diterima_kalau_notice_channel_terdaftar(): void
    {
        $receipt = $this->registerHappyPath();
        $this->daftarkanNoticeChannel($receipt->accountId);
        $request = $this->permintaanGuardian($receipt->accountId);

        (new FreezeService)->apply(
            $request,
            $request->signWith($this->guardianSeed(0)),
            $this->recoveryPolicy(),
            1_767_400_600,
        );

        $this->assertSame('frozen', WalletAccountRecord::query()->findOrFail($receipt->accountId)->status);
        $this->assertDatabaseHas('dwallet_freeze_requests', [
            'request_id' => 'freezereq_0001',
            'initiated_by' => HolderFreezeRequest::BY_GUARDIAN,
            // Ter-atribusi: siapa yang membekukan tercatat. Griefing guardian
            // tidak hilang, tapi jadi terlihat.
            'guardian_member_id' => 'member_guardian_0',
        ]);
    }

    public function test_guardian_yang_tak_terdaftar_di_policy_ditolak(): void
    {
        $receipt = $this->registerHappyPath();
        $this->daftarkanNoticeChannel($receipt->accountId);
        $request = $this->permintaanGuardian($receipt->accountId, 'member_orang_lain');

        $this->expectExceptionMessage('tidak terdaftar di RecoveryPolicy');
        (new FreezeService)->apply($request, $request->signWith($this->guardianSeed(0)), $this->recoveryPolicy(), 1_767_400_600);
    }

    public function test_signature_guardian_dari_kunci_lain_ditolak(): void
    {
        $receipt = $this->registerHappyPath();
        $this->daftarkanNoticeChannel($receipt->accountId);
        $request = $this->permintaanGuardian($receipt->accountId);

        // Guardian yang benar, tapi tanda tangan bukan miliknya — nama di daftar
        // tak pernah cukup, yang menentukan penguasaan kuncinya.
        $this->expectExceptionMessage('Signature guardian tidak valid');
        (new FreezeService)->apply($request, $request->signWith($this->guardianSeed(2)), $this->recoveryPolicy(), 1_767_400_600);
    }

    public function test_unfreeze_mengembalikan_status_dan_meninggalkan_jejak(): void
    {
        $receipt = $this->registerHappyPath();
        $this->daftarkanNoticeChannel($receipt->accountId);
        $request = $this->permintaanGuardian($receipt->accountId);
        $service = new FreezeService;

        $service->apply($request, $request->signWith($this->guardianSeed(0)), $this->recoveryPolicy(), 1_767_400_600);
        $service->lift('freezereq_0001', 1_767_400_900);

        $this->assertSame('active', WalletAccountRecord::query()->findOrFail($receipt->accountId)->status);
        $this->assertSame(FreezeRequestRecord::STATUS_LIFTED, FreezeRequestRecord::query()->findOrFail('freezereq_0001')->status);
        $this->assertDatabaseHas('dwallet_directory_events', [
            'account_id' => $receipt->accountId,
            'event_type' => 'freeze_lifted',
        ]);
    }

    public function test_binding_ikut_beku_supaya_transaksi_baru_terblokir(): void
    {
        $receipt = $this->registerHappyPath();
        $request = new HolderFreezeRequest(
            requestId: 'freezereq_holder',
            accountId: $receipt->accountId,
            initiatedBy: HolderFreezeRequest::BY_RECOVERY_KEY,
            requestedAt: 1_767_400_600,
        );

        (new FreezeService)->apply($request, $request->signWith((string) $this->bundle->recoverySeedHex), null, 1_767_400_600);

        // Status account saja tak cukup: aturan #6 memeriksa BINDING aktif, jadi
        // binding yang tetap `active` membuat freeze tak berpengaruh pada jalur
        // yang justru menegakkannya.
        $this->assertDatabaseHas('dwallet_bindings', ['account_id' => $receipt->accountId, 'status' => 'frozen']);
    }
}
