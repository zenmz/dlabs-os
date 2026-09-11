<?php

namespace Tests\Feature\Wallet;

use App\Support\Canonical;
use App\Wallet\Cert\MembershipCert;
use App\Wallet\DomainSeparation;
use App\Wallet\Store\Ingest\DirectoryIngestPipeline;
use App\Wallet\Store\Ingest\IngestOutcome;
use App\Wallet\Store\Models\DirectoryKeyEpochRecord;
use App\Wallet\Store\Models\MembershipRecord;
use App\Wallet\Store\Models\QuarantinedEventRecord;
use App\Wallet\Store\Views\SqliteTrustDirectoryView;
use App\Wallet\Transport\DirectoryKeyEpoch;
use App\Wallet\Transport\DirectorySeal;
use App\Wallet\Transport\MemberKeyEnvelope;
use App\Wallet\Transport\WalletTopic;
use App\Wallet\Transport\WireCodec;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\TestCase;

/**
 * Replikasi TrustDirectory: yang lewat kabel tersegel, dan yang bisa membukanya
 * hanya anggota pool.
 *
 * Tiga peran diperankan di sini — issuer, anggota, orang luar — dengan kunci
 * identitas yang benar-benar berbeda. Orang luar menerima **amplop yang sama
 * persis** dengan anggota; itu memang bentuk nyatanya di mesh, dan yang
 * membedakan keduanya bukan siapa yang menerima melainkan siapa yang punya
 * amplop kunci epoch.
 */
class DirectoryReplicationTest extends TestCase
{
    use RefreshDatabase;

    private string $poolId = 'pool_kencana';

    private string $issuerSeed;

    private string $anggotaSeed;

    private string $orangLuarSeed;

    protected function setUp(): void
    {
        parent::setUp();

        $this->issuerSeed = bin2hex(random_bytes(32));
        $this->anggotaSeed = bin2hex(random_bytes(32));
        $this->orangLuarSeed = bin2hex(random_bytes(32));
    }

    public function test_anggota_membaca_membership_dari_event_tersegel(): void
    {
        $pipeline = $this->pipelineAnggota();

        $pipeline->ingest($this->epochEnvelope(1, ['member_anggota' => $this->pubkey($this->anggotaSeed)]), time());
        $hasil = $pipeline->ingest($this->membershipEnvelope(1, 'member_anggota', MembershipCert::STATUS_ACTIVE, 0), time());

        $this->assertSame(IngestOutcome::Valid, $hasil->outcome, (string) $hasil->reason);

        $membership = (new SqliteTrustDirectoryView)->membershipFor('member_anggota', 0);

        $this->assertNotNull($membership);
        $this->assertTrue($membership->canTransact());
    }

    public function test_orang_luar_menerima_byte_yang_sama_tapi_tak_dapat_membacanya(): void
    {
        $epoch = $this->epochEnvelope(1, ['member_anggota' => $this->pubkey($this->anggotaSeed)]);
        $membership = $this->membershipEnvelope(1, 'member_anggota', MembershipCert::STATUS_ACTIVE, 0);

        $luar = $this->pipelineOrangLuar();
        $luar->ingest($epoch, time());
        $hasil = $luar->ingest($membership, time());

        // Alasannya disebut, bukan diam: "aku bukan penerima epoch ini" adalah
        // kondisi yang harus terlihat di node, bukan disimpulkan dari tabel
        // yang kosong.
        $this->assertSame(IngestOutcome::Invalid, $hasil->outcome);
        $this->assertStringContainsString('bukan untuk node ini', (string) $hasil->reason);
        $this->assertSame(0, MembershipRecord::query()->count());

        // Epoch-nya tetap tersimpan — histori utuh — tapi tanpa kuncinya.
        $this->assertFalse(DirectoryKeyEpochRecord::query()->firstOrFail()->readable());

        // Dan yang menentukan: nama serta isi tak pernah muncul di byte yang ia pegang.
        $this->assertStringNotContainsString('member_anggota', (string) json_encode($membership));
    }

    public function test_event_yang_tiba_sebelum_kunci_epoch_dikarantina_lalu_terbuka(): void
    {
        $pipeline = $this->pipelineAnggota();

        $hasil = $pipeline->ingest($this->membershipEnvelope(1, 'member_anggota', MembershipCert::STATUS_ACTIVE, 0), time());

        $this->assertSame(IngestOutcome::Quarantined, $hasil->outcome);
        $this->assertSame(1, QuarantinedEventRecord::query()->count());

        $pipeline->ingest($this->epochEnvelope(1, ['member_anggota' => $this->pubkey($this->anggotaSeed)]), time());
        $terbuka = $pipeline->reprocessQuarantine(time());

        $this->assertSame(1, $terbuka);
        $this->assertSame(1, MembershipRecord::query()->count());
    }

    public function test_suspension_berlaku_mulai_sequence_nya_dan_tak_menghapus_masa_lalu(): void
    {
        $pipeline = $this->pipelineAnggota();
        $pipeline->ingest($this->epochEnvelope(1, ['member_anggota' => $this->pubkey($this->anggotaSeed)]), time());
        $pipeline->ingest($this->membershipEnvelope(1, 'member_anggota', MembershipCert::STATUS_ACTIVE, 0), time());
        $pipeline->ingest($this->membershipEnvelope(1, 'member_anggota', MembershipCert::STATUS_SUSPENDED, 5), time());

        $view = new SqliteTrustDirectoryView;

        // Invariant #4 dalam bentuk yang bisa diperiksa: transaksi lama tetap
        // dinilai dengan status lama. Kalau suspension menimpa barisnya, node
        // yang memverifikasi ulang chain lama akan menolak block yang dulu ia
        // terima sendiri.
        $this->assertTrue($view->membershipFor('member_anggota', 4)?->canTransact());
        $this->assertFalse($view->membershipFor('member_anggota', 5)?->canTransact());
    }

    public function test_signature_issuer_palsu_atas_membership_ditolak(): void
    {
        $pipeline = $this->pipelineAnggota();
        $pipeline->ingest($this->epochEnvelope(1, ['member_anggota' => $this->pubkey($this->anggotaSeed)]), time());

        $envelope = $this->membershipEnvelope(1, 'member_anggota', MembershipCert::STATUS_ACTIVE, 0, bin2hex(random_bytes(32)));

        $hasil = $pipeline->ingest($envelope, time());

        $this->assertSame(IngestOutcome::Invalid, $hasil->outcome);
        $this->assertStringContainsString('signature issuer', (string) $hasil->reason);
        $this->assertSame(0, MembershipRecord::query()->count());
    }

    public function test_daftar_penerima_epoch_tak_membocorkan_siapa_anggota_pool(): void
    {
        $epoch = $this->epochEnvelope(1, ['member_anggota' => $this->pubkey($this->anggotaSeed)]);

        // Isi event directory memang tersegel, tapi event EPOCH membawa daftar
        // penerimanya apa adanya. Saat daftar itu berkunci `member_id`, siapa
        // pun yang menerima feed bisa membaca daftar anggota pool — bukan isi
        // profil, tetap saja data directory (invariant #8). Ditemukan dengan
        // membaca byte di harness, bukan dengan membaca kode.
        $wire = (string) json_encode($epoch);

        $this->assertStringNotContainsString('member_anggota', $wire);
        $this->assertStringContainsString(
            DirectoryKeyEpoch::index($this->poolId, 1, $this->pubkey($this->anggotaSeed)),
            $wire,
        );
    }

    public function test_epoch_baru_tak_lagi_memuat_amplop_untuk_member_yang_keluar(): void
    {
        $pipeline = $this->pipelineAnggota();
        $pipeline->ingest($this->epochEnvelope(1, ['member_anggota' => $this->pubkey($this->anggotaSeed)]), time());

        // Epoch 2 diterbitkan tanpa amplop untuk anggota: bentuk konkret
        // "pencabutan akses baca". Ia tetap bisa membaca yang sudah pernah
        // dilihatnya — itu memang tak bisa ditarik — dan berhenti di situ.
        $pipeline->ingest($this->epochEnvelope(2, ['member_lain' => $this->pubkey(bin2hex(random_bytes(32)))]), time());

        $this->assertTrue(DirectoryKeyEpochRecord::query()->where('epoch', 1)->firstOrFail()->readable());
        $this->assertFalse(DirectoryKeyEpochRecord::query()->where('epoch', 2)->firstOrFail()->readable());

        $hasil = $pipeline->ingest($this->membershipEnvelope(2, 'member_baru', MembershipCert::STATUS_ACTIVE, 9), time());

        $this->assertSame(IngestOutcome::Invalid, $hasil->outcome);
        $this->assertStringContainsString('bukan untuk node ini', (string) $hasil->reason);
    }

    /** @param  array<string, string>  $members */
    private function epochEnvelope(int $epoch, array $members): array
    {
        $key = $this->epochKey($epoch);

        $envelopes = [];
        foreach ($members as $pubkey) {
            $envelopes[DirectoryKeyEpoch::index($this->poolId, $epoch, $pubkey)] = MemberKeyEnvelope::sealFor($key, $pubkey);
        }

        $struct = new DirectoryKeyEpoch($this->poolId, $epoch, $envelopes, time(), 'issuer_a');

        return WireCodec::encodeDirectoryKeyEpoch($struct, $struct->signWith($this->issuerSeed));
    }

    /** @var array<int, string> */
    private array $epochKeys = [];

    /**
     * Kunci epoch dibuat sekali lalu dipakai ulang — termasuk kalau event
     * directory-nya disegel SEBELUM event epoch-nya terbit. Urutan itu bukan
     * kasus pinggiran: di gossip, urutan kedatangan tak pernah dijamin, dan
     * skenario karantina justru membutuhkan urutan terbalik.
     */
    private function epochKey(int $epoch): string
    {
        return $this->epochKeys[$epoch] ??= DirectorySeal::generateKeyHex();
    }

    private function membershipEnvelope(int $epoch, string $memberId, string $status, int $effectiveSequence, ?string $seedPenandatangan = null): array
    {
        $cert = new MembershipCert(
            memberId: $memberId,
            poolId: $this->poolId,
            memberIdentityPubkey: $this->pubkey($this->anggotaSeed),
            memberProfileHash: str_repeat('c3', 32),
            endorsementRefs: [],
            validFrom: 1_767_312_000,
            status: $status,
            issuerId: 'issuer_a',
        );

        $sealed = DirectorySeal::seal(
            [
                'payload' => $cert->payload(),
                'signature' => $cert->signWith($seedPenandatangan ?? $this->issuerSeed),
                'effective_sequence' => $effectiveSequence,
            ],
            $this->epochKey($epoch),
            WalletTopic::directoryFeedId($this->poolId),
            $epoch,
            DomainSeparation::OBJECT_MEMBERSHIP_CERT,
        );

        return WireCodec::encodeDirectory(DomainSeparation::OBJECT_MEMBERSHIP_CERT, $sealed, 'issuer_a');
    }

    private function pipelineAnggota(): DirectoryIngestPipeline
    {
        return new DirectoryIngestPipeline($this->poolId, $this->pubkey($this->issuerSeed), 'member_anggota', $this->anggotaSeed);
    }

    private function pipelineOrangLuar(): DirectoryIngestPipeline
    {
        return new DirectoryIngestPipeline($this->poolId, $this->pubkey($this->issuerSeed), 'member_orang_luar', $this->orangLuarSeed);
    }

    private function pubkey(string $seed): string
    {
        return Canonical::keypairFromSeed($seed)['public_hex'];
    }
}
