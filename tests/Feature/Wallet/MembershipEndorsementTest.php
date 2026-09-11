<?php

namespace Tests\Feature\Wallet;

use App\Support\Canonical;
use App\Wallet\Cert\MemberEndorsement;
use App\Wallet\Cert\MembershipCert;
use App\Wallet\Cert\MembershipRequest;
use App\Wallet\Store\Models\MembershipRecord;
use App\Wallet\Store\Views\EndorsementPatternReport;
use App\Wallet\Store\Views\SqliteTrustDirectoryView;
use DLabs\DWalletIssuerKit\Issuance\IssuanceRejected;
use DLabs\DWalletIssuerKit\Issuance\MembershipIssuanceService;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\TestCase;

/**
 * Gerbang masuk pool: dua introducer aktif yang BERBEDA, diuji dari sisi
 * penyerang.
 *
 * Yang membuat test ini berarti bukan jalur bahagianya, melainkan enam bentuk
 * kecurangan yang masing-masing lolos kalau satu pemeriksaan saja dilepas —
 * dan tiap penolakan menuntut **alasan bernama**, bukan sekadar "ditolak".
 * Pelajaran F1b berlaku sama di sini: permintaan yang curang biasanya melanggar
 * lebih dari satu hal.
 */
class MembershipEndorsementTest extends TestCase
{
    use RefreshDatabase;

    private string $poolId = 'pool_kencana';

    private string $issuerSeed;

    /** @var array<string, string> member_id → seed identitas */
    private array $seeds = [];

    protected function setUp(): void
    {
        parent::setUp();

        $this->issuerSeed = bin2hex(random_bytes(32));

        foreach (['member_rani', 'member_dedi', 'member_skors'] as $memberId) {
            $this->seeds[$memberId] = bin2hex(random_bytes(32));
            $this->seedMember($memberId, MembershipCert::STATUS_ACTIVE, 0);
        }

        $this->seedMember('member_skors', MembershipCert::STATUS_SUSPENDED, 1);
    }

    public function test_dua_introducer_aktif_menerbitkan_keanggotaan(): void
    {
        $request = $this->request();

        $cert = $this->service()->issue(
            $request,
            $request->signWith($this->calonSeed()),
            [$this->endorsement($request, 'member_rani'), $this->endorsement($request, 'member_dedi')],
            'member_baru',
            2,
            time(),
        );

        $this->assertSame(MembershipCert::STATUS_ACTIVE, $cert->status);
        $this->assertCount(2, $cert->endorsementRefs);
        $this->assertTrue((new SqliteTrustDirectoryView)->membershipFor('member_baru', 2)?->canTransact());
    }

    public function test_satu_introducer_saja_tidak_cukup(): void
    {
        $request = $this->request();

        $this->assertRejected(
            IssuanceRejected::ENDORSEMENT_INSUFFICIENT,
            fn () => $this->service()->issue(
                $request,
                $request->signWith($this->calonSeed()),
                [$this->endorsement($request, 'member_rani')],
                'member_baru',
                2,
                time(),
            ),
        );
    }

    public function test_satu_orang_menandatangani_dua_kali_bukan_dua_introducer(): void
    {
        $request = $this->request();

        // Bentuk Sybil termurah yang ada, dan yang paling mudah luput: hitungan
        // barisnya memang menunjukkan angka dua.
        $this->assertRejected(
            IssuanceRejected::INTRODUCER_DUPLICATE,
            fn () => $this->service()->issue(
                $request,
                $request->signWith($this->calonSeed()),
                [$this->endorsement($request, 'member_rani'), $this->endorsement($request, 'member_rani', 'endorsement_kedua')],
                'member_baru',
                2,
                time(),
            ),
        );
    }

    public function test_endorsement_yang_ditandatangani_kunci_lain_ditolak(): void
    {
        $request = $this->request();

        $palsu = $this->endorsement($request, 'member_dedi');
        $palsu['signature'] = $palsu['endorsement']->signWith(bin2hex(random_bytes(32)));

        $this->assertRejected(
            IssuanceRejected::ENDORSEMENT_SIGNATURE_INVALID,
            fn () => $this->service()->issue(
                $request,
                $request->signWith($this->calonSeed()),
                [$this->endorsement($request, 'member_rani'), $palsu],
                'member_baru',
                2,
                time(),
            ),
        );
    }

    public function test_introducer_yang_sudah_diskors_saat_menandatangani_ditolak(): void
    {
        $request = $this->request();

        // Endorsement adalah tindakan titik-waktu: yang dilarang bukan
        // introducer yang KELAK diskors (cert lama tetap sah), melainkan yang
        // SUDAH diskors saat ia menandatangani.
        $this->assertRejected(
            IssuanceRejected::INTRODUCER_NOT_ACTIVE,
            fn () => $this->service()->issue(
                $request,
                $request->signWith($this->calonSeed()),
                [$this->endorsement($request, 'member_rani'), $this->endorsement($request, 'member_skors', 'endorsement_skors', 3)],
                'member_baru',
                4,
                time(),
            ),
        );
    }

    public function test_endorsement_atas_permintaan_lain_tak_dapat_dipindahkan(): void
    {
        $request = $this->request();
        $lain = $this->request('req_lain', 'Nama Lain');

        // Yang ditandatangani introducer adalah ISI permintaan. Kalau yang
        // ditandatangani cuma `request_id`, amplop ini akan lolos — dan
        // introducer-nya tak akan pernah tahu ia menjamin orang yang berbeda.
        $dipindah = $this->endorsement($lain, 'member_dedi');
        $dipindah['endorsement'] = new MemberEndorsement(
            endorsementId: 'endorsement_pindah',
            requestId: $request->requestId,
            requestHash: $lain->endorsableHash(),
            poolId: $this->poolId,
            introducerMemberId: 'member_dedi',
            introducerSequence: 0,
            endorsedAt: time(),
        );

        $this->assertRejected(
            IssuanceRejected::ENDORSEMENT_WRONG_REQUEST,
            fn () => $this->service()->issue(
                $request,
                $request->signWith($this->calonSeed()),
                [$this->endorsement($request, 'member_rani'), $dipindah],
                'member_baru',
                2,
                time(),
            ),
        );
    }

    public function test_permintaan_tanpa_bukti_penguasaan_kunci_ditolak(): void
    {
        $request = $this->request();

        $this->assertRejected(
            IssuanceRejected::REQUEST_PROOF_INVALID,
            fn () => $this->service()->issue(
                $request,
                $request->signWith(bin2hex(random_bytes(32))),
                [$this->endorsement($request, 'member_rani'), $this->endorsement($request, 'member_dedi')],
                'member_baru',
                2,
                time(),
            ),
        );
    }

    public function test_klaster_endorsement_terlihat_di_laporan_walau_gerbangnya_lolos(): void
    {
        // Dua member baru yang penjaminnya PERSIS orang yang sama. Gerbangnya
        // memang meloloskan ini — dokumen sendiri menyatakan sisanya urusan
        // review pola — dan yang bisa dilakukan mesin adalah membuat polanya
        // terlihat alih-alih disimpulkan.
        foreach (['member_baru_a', 'member_baru_b'] as $i => $memberId) {
            $request = $this->request('req_'.$memberId, 'Calon '.$i);

            $this->service()->issue(
                $request,
                $request->signWith($this->calonSeed()),
                [$this->endorsement($request, 'member_rani', 'endo_a_'.$i), $this->endorsement($request, 'member_dedi', 'endo_b_'.$i)],
                $memberId,
                2,
                time(),
            );
        }

        $report = new EndorsementPatternReport;
        $klaster = $report->clusters($this->poolId);

        $this->assertCount(1, $klaster);
        $this->assertEqualsCanonicalizing(['member_baru_a', 'member_baru_b'], $klaster[0]['members']);

        $perIntroducer = $report->byIntroducer($this->poolId);
        $this->assertSame(2, $perIntroducer[0]['endorsed']);
        $this->assertSame(5000, $perIntroducer[0]['share_bps']);
    }

    private function assertRejected(string $reason, callable $aksi): void
    {
        try {
            $aksi();
            $this->fail("seharusnya ditolak dengan alasan {$reason}");
        } catch (IssuanceRejected $e) {
            $this->assertSame($reason, $e->reason, $e->getMessage());
        }
    }

    private function service(): MembershipIssuanceService
    {
        return new MembershipIssuanceService(new SqliteTrustDirectoryView, $this->poolId, 'issuer_a', $this->issuerSeed, 2);
    }

    private function request(string $requestId = 'req_baru', string $nama = 'Calon Baru'): MembershipRequest
    {
        return new MembershipRequest(
            requestId: $requestId,
            poolId: $this->poolId,
            displayName: $nama,
            memberIdentityPubkey: Canonical::keypairFromSeed($this->calonSeed())['public_hex'],
            profilePhotoHash: null,
            contactEndpointIds: ['endpoint_calon'],
            createdAt: 1_767_400_000,
        );
    }

    /** @return array{endorsement: MemberEndorsement, signature: string} */
    private function endorsement(MembershipRequest $request, string $introducer, string $id = 'endorsement_1', int $sequence = 0): array
    {
        $endorsement = new MemberEndorsement(
            endorsementId: $id.'_'.$introducer,
            requestId: $request->requestId,
            requestHash: $request->endorsableHash(),
            poolId: $this->poolId,
            introducerMemberId: $introducer,
            introducerSequence: $sequence,
            endorsedAt: 1_767_400_100,
        );

        return ['endorsement' => $endorsement, 'signature' => $endorsement->signWith($this->seeds[$introducer])];
    }

    private function calonSeed(): string
    {
        return $this->seeds['calon'] ??= bin2hex(random_bytes(32));
    }

    private function seedMember(string $memberId, string $status, int $effectiveSequence): void
    {
        $cert = new MembershipCert(
            memberId: $memberId,
            poolId: $this->poolId,
            memberIdentityPubkey: Canonical::keypairFromSeed($this->seeds[$memberId])['public_hex'],
            memberProfileHash: str_repeat('d4', 32),
            endorsementRefs: [],
            validFrom: 1_767_300_000,
            status: $status,
            issuerId: 'issuer_a',
        );

        MembershipRecord::query()->create([
            'member_id' => $memberId,
            'pool_id' => $this->poolId,
            'member_identity_pubkey' => $cert->memberIdentityPubkey,
            'member_profile_hash' => $cert->memberProfileHash,
            'endorsement_refs' => [],
            'status' => $status,
            'valid_from' => $cert->validFrom,
            'effective_sequence' => $effectiveSequence,
            'issuer_id' => 'issuer_a',
            'payload' => $cert->payload(),
            'issuer_signature' => $cert->signWith($this->issuerSeed),
            'recorded_at' => 1_767_300_000,
        ]);
    }
}
