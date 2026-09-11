<?php

namespace Tests\Feature\Licensing;

use App\Events\EntitlementChanged;
use App\Licensing\Canonical;
use App\Licensing\Capability;
use App\Licensing\Cert\ResellerCert;
use App\Licensing\Governance\AuthorityEvent;
use App\Licensing\Governance\QuotaTopup;
use App\Licensing\License\IssuerEvent;
use App\Licensing\License\LicensePayload;
use App\Licensing\Store\AuthorityIngestPipeline;
use App\Licensing\Store\CheckpointBuilder;
use App\Licensing\Store\EntitlementCacheUpdater;
use App\Licensing\Store\IngestOutcome;
use App\Licensing\Store\LicenseIngestPipeline;
use App\Licensing\Store\LicenseStore;
use App\Licensing\Store\Models\EntitlementCacheRecord;
use App\Licensing\Store\Models\StoredAuthorityEvent;
use App\Licensing\Store\Models\StoredIssuerEvent;
use App\Licensing\Store\RollbackDetectedException;
use App\Licensing\Store\StaticRootPolicyResolver;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Illuminate\Support\Facades\Event;
use Tests\Feature\Licensing\Concerns\BuildsLicenseFixtures;
use Tests\TestCase;

/**
 * Gate G2 (60-decision-register.md §C) — 10 kriteria, diuji langsung atas
 * ingest pipeline (event sintetis, deterministik) tanpa jaringan P2P nyata
 * (lihat catatan Context di plan Fase 2: semua kriteria G2 adalah properti
 * local store/ingest, bukan mesh gossip lintas node).
 */
class LicenseIngestPipelineTest extends TestCase
{
    use BuildsLicenseFixtures;
    use RefreshDatabase;

    private const int ROOT_EPOCH = 1;

    private const array ROOT_SEEDS = [1, 2, 3];

    private LicenseIngestPipeline $issuerPipeline;

    private AuthorityIngestPipeline $authorityPipeline;

    private LicenseStore $store;

    protected function setUp(): void
    {
        parent::setUp();

        $policy = $this->rootPolicy(self::ROOT_EPOCH, self::ROOT_SEEDS, threshold: 2);
        $resolver = new StaticRootPolicyResolver([self::ROOT_EPOCH => $policy]);
        $certResolver = $this->certResolver();

        $this->issuerPipeline = new LicenseIngestPipeline($certResolver);
        $this->authorityPipeline = new AuthorityIngestPipeline($resolver, $certResolver);
        $this->store = new LicenseStore($this->issuerPipeline, $this->authorityPipeline);
    }

    /** Root langsung terbitkan ResellerCert (genesis authority, sequence=1). */
    private function bootstrapResellerCert(string $certId = 'reseller-1', int $holderSeed = 10, int $baseQuota = 5): ResellerCert
    {
        $cert = $this->resellerCert($certId, $holderSeed, $baseQuota, self::ROOT_EPOCH, self::ROOT_SEEDS);
        $event = $this->certIssueEvent('ae-cert-'.$certId, 1, null, $cert, 'reseller', self::ROOT_EPOCH, self::ROOT_SEEDS);

        $result = $this->authorityPipeline->ingest($event);
        $this->assertSame(IngestOutcome::Valid, $result->outcome, $result->reason ?? '');

        return $cert;
    }

    // --- G2 #1: dua reseller append paralel tanpa conflict key -----------

    public function test_g2_1_dua_reseller_append_paralel_tanpa_conflict_key(): void
    {
        $certA = $this->bootstrapResellerCert('reseller-A', 10);
        $certB = $this->bootstrapResellerCert('reseller-B', 11);

        $payloadA = $this->licensePayload(LicensePayload::TYPE_ISSUE, 'lic-A');
        $eventA = $this->issuerEvent(10, 'reseller-A', 1, null, IssuerEvent::ACTION_ISSUE, 1, $payloadA);

        $payloadB = $this->licensePayload(LicensePayload::TYPE_ISSUE, 'lic-B');
        $eventB = $this->issuerEvent(11, 'reseller-B', 1, null, IssuerEvent::ACTION_ISSUE, 1, $payloadB);

        $resultA = $this->issuerPipeline->ingest($eventA);
        $resultB = $this->issuerPipeline->ingest($eventB);

        $this->assertSame(IngestOutcome::Valid, $resultA->outcome, $resultA->reason ?? '');
        $this->assertSame(IngestOutcome::Valid, $resultB->outcome, $resultB->reason ?? '');
        $this->assertNotSame($resultA->eventHash, $resultB->eventHash);
        $this->assertSame(2, StoredIssuerEvent::query()->where('status', 'valid')->count());
    }

    // --- G2 #2: urutan ingest acak menghasilkan set event sama ------------

    public function test_g2_2_urutan_ingest_acak_menghasilkan_set_event_final_sama(): void
    {
        $cert = $this->bootstrapResellerCert();
        $payload1 = $this->licensePayload(LicensePayload::TYPE_ISSUE, 'lic-1');
        $event1 = $this->issuerEvent(10, 'reseller-1', 1, null, IssuerEvent::ACTION_ISSUE, 1, $payload1);
        $payload2 = $this->licensePayload(LicensePayload::TYPE_RENEW, 'lic-1', replaces: $payload1->commitment(), salt: 'bb');
        $event2 = $this->issuerEvent(10, 'reseller-1', 2, $event1->eventHash(), IssuerEvent::ACTION_RENEW, 1, $payload2, replaces: $payload1->commitment());

        // Urutan TERBALIK: anak duluan -> quarantine -> reprocess setelah induk masuk.
        $this->issuerPipeline->ingest($event2);
        $this->assertSame(StoredIssuerEvent::STATUS_QUARANTINED, StoredIssuerEvent::find($event2->eventHash())->status);

        $this->issuerPipeline->ingest($event1);
        $this->store->reprocessQuarantine();

        $this->assertSame(StoredIssuerEvent::STATUS_VALID, StoredIssuerEvent::find($event1->eventHash())->status);
        $this->assertSame(StoredIssuerEvent::STATUS_VALID, StoredIssuerEvent::find($event2->eventHash())->status);
        $this->assertSame(2, StoredIssuerEvent::query()->where('status', 'valid')->count());
    }

    // --- G2 #3: invalid put tak pernah masuk authoritative store, no wire delete ---

    public function test_g2_3_signature_invalid_ditolak_tak_masuk_store(): void
    {
        $this->bootstrapResellerCert();
        $payload = $this->licensePayload(LicensePayload::TYPE_ISSUE, 'lic-1');
        $event = $this->issuerEvent(10, 'reseller-1', 1, null, IssuerEvent::ACTION_ISSUE, 1, $payload);

        // Tandatangani dgn key LAIN (bukan holder cert) -> signature invalid.
        $forged = $event->withSignature($event->signWith($this->seedHex(999)));

        $result = $this->issuerPipeline->ingest($forged);

        $this->assertSame(IngestOutcome::Invalid, $result->outcome);
        $this->assertSame(0, StoredIssuerEvent::query()->count());
    }

    public function test_g2_3_tidak_ada_method_delete_di_store(): void
    {
        $this->assertFalse(method_exists(LicenseStore::class, 'delete'));
        $this->assertFalse(method_exists(LicenseIngestPipeline::class, 'delete'));
    }

    // --- G2 #4: missing parent/ref -> quarantine -> otomatis valid setelah data datang ---

    public function test_g2_4_missing_parent_quarantine_lalu_valid_setelah_parent_datang(): void
    {
        $this->bootstrapResellerCert();
        $payload1 = $this->licensePayload(LicensePayload::TYPE_ISSUE, 'lic-1');
        $event1 = $this->issuerEvent(10, 'reseller-1', 1, null, IssuerEvent::ACTION_ISSUE, 1, $payload1);
        $payload2 = $this->licensePayload(LicensePayload::TYPE_RENEW, 'lic-1', replaces: $payload1->commitment(), salt: 'bb');
        $event2 = $this->issuerEvent(10, 'reseller-1', 2, $event1->eventHash(), IssuerEvent::ACTION_RENEW, 1, $payload2, replaces: $payload1->commitment());

        $result = $this->issuerPipeline->ingest($event2);
        $this->assertSame(IngestOutcome::Quarantined, $result->outcome);

        $this->issuerPipeline->ingest($event1);
        $reprocessed = $this->store->reprocessQuarantine();

        $this->assertSame(StoredIssuerEvent::STATUS_VALID, StoredIssuerEvent::find($event2->eventHash())->status);
        $this->assertTrue(collect($reprocessed)->contains(fn ($r) => $r->eventHash === $event2->eventHash() && $r->outcome === IngestOutcome::Valid));
    }

    // --- G2 #5: same issuer+sequence dua hash -> fork terdeteksi, tak ada LWW ---

    public function test_g2_5_fork_issuer_terdeteksi_dan_kedua_cabang_tetap_valid(): void
    {
        $this->bootstrapResellerCert();
        $payload1 = $this->licensePayload(LicensePayload::TYPE_ISSUE, 'lic-1');
        $event1 = $this->issuerEvent(10, 'reseller-1', 1, null, IssuerEvent::ACTION_ISSUE, 1, $payload1);
        $this->issuerPipeline->ingest($event1);

        // "Key dipakai paralel": dua mesin sama-sama menerbitkan sequence=2 dgn license berbeda.
        $payloadA = $this->licensePayload(LicensePayload::TYPE_ISSUE, 'lic-A', salt: 'bb');
        $eventA = $this->issuerEvent(10, 'reseller-1', 2, $event1->eventHash(), IssuerEvent::ACTION_ISSUE, 2, $payloadA);
        $payloadB = $this->licensePayload(LicensePayload::TYPE_ISSUE, 'lic-B', salt: 'cc');
        $eventB = $this->issuerEvent(10, 'reseller-1', 2, $event1->eventHash(), IssuerEvent::ACTION_ISSUE, 2, $payloadB);

        $resultA = $this->issuerPipeline->ingest($eventA);
        $resultB = $this->issuerPipeline->ingest($eventB);

        $this->assertSame(IngestOutcome::Valid, $resultA->outcome, $resultA->reason ?? '');
        $this->assertSame(IngestOutcome::Valid, $resultB->outcome, $resultB->reason ?? '');
        $this->assertContains($this->keypair(10)['public_hex'], $this->store->forkedIssuers());
    }

    // --- G2 #6: governance fork (authority_id+sequence sama, hash beda) terdeteksi ---

    public function test_g2_6_governance_fork_terdeteksi(): void
    {
        $certA = $this->resellerCert('reseller-fork', 20, 5, self::ROOT_EPOCH, self::ROOT_SEEDS);
        $eventA = $this->certIssueEvent('ae-fork-a', 1, null, $certA, 'reseller', self::ROOT_EPOCH, self::ROOT_SEEDS);

        $certB = $this->resellerCert('reseller-fork', 20, 999, self::ROOT_EPOCH, self::ROOT_SEEDS); // quota beda -> hash beda
        $eventB = $this->certIssueEvent('ae-fork-b', 1, null, $certB, 'reseller', self::ROOT_EPOCH, self::ROOT_SEEDS);

        $this->assertNotSame($eventA->eventHash(), $eventB->eventHash());

        $resultA = $this->authorityPipeline->ingest($eventA);
        $resultB = $this->authorityPipeline->ingest($eventB);

        $this->assertSame(IngestOutcome::Valid, $resultA->outcome, $resultA->reason ?? '');
        $this->assertSame(IngestOutcome::Valid, $resultB->outcome, $resultB->reason ?? '');
        $this->assertContains('root:epoch1', $this->store->forkedAuthorities());
    }

    // --- G2 #7: authority genesis; event dari cert belum tiba -> quarantine -> valid setelah cert-issue datang ---

    public function test_g2_7_authority_genesis_dan_quarantine_menunggu_cert(): void
    {
        // quota-topup ditandatangani operational admin yg CERT-nya BELUM di-ingest.
        $adminCert = $this->operationalCert('admin-1', 30, [Capability::ResellerTopup->value], self::ROOT_EPOCH, self::ROOT_SEEDS);
        $topup = new QuotaTopup('topup-1', 'reseller-1', 3, 2000, QuotaTopup::REASON_PREPAID_CREDIT);

        $template = new AuthorityEvent(
            'dlabsos-production-v1', 'ae-topup-1', AuthorityEvent::ACTION_QUOTA_TOPUP, 'admin-1',
            $this->keypair(30)['public_hex'], 1, null, $topup->toArray(), self::ROOT_EPOCH, null, null,
        );
        $topupEvent = new AuthorityEvent(
            'dlabsos-production-v1', 'ae-topup-1', AuthorityEvent::ACTION_QUOTA_TOPUP, 'admin-1',
            $this->keypair(30)['public_hex'], 1, null, $topup->toArray(), self::ROOT_EPOCH,
            Canonical::sign($template->signingBytes(), $this->seedHex(30)), null,
        );

        $result = $this->authorityPipeline->ingest($topupEvent);
        $this->assertSame(IngestOutcome::Quarantined, $result->outcome);

        // cert admin-1 baru sekarang tiba.
        $certEvent = $this->certIssueEvent('ae-cert-admin-1', 1, null, $adminCert, 'operational-signer', self::ROOT_EPOCH, self::ROOT_SEEDS);
        $certResult = $this->authorityPipeline->ingest($certEvent);
        $this->assertSame(IngestOutcome::Valid, $certResult->outcome, $certResult->reason ?? '');
        $this->assertSame(1, StoredAuthorityEvent::find($certEvent->eventHash())->authority_sequence);
        $this->assertNull(StoredAuthorityEvent::find($certEvent->eventHash())->prev_authority_hash);

        $this->store->reprocessQuarantine();
        $this->assertSame(StoredAuthorityEvent::STATUS_VALID, StoredAuthorityEvent::find($topupEvent->eventHash())->status);
    }

    // --- G2 #8: dua root:epoch aktif tanpa root-rotate penghubung ditolak ---

    public function test_g2_8_epoch_baru_tanpa_root_rotate_ditolak(): void
    {
        $policyEpoch2 = $this->rootPolicy(2, [4, 5, 6], threshold: 2);
        $resolverWithEpoch2 = new StaticRootPolicyResolver([
            self::ROOT_EPOCH => $this->rootPolicy(self::ROOT_EPOCH, self::ROOT_SEEDS, 2),
            2 => $policyEpoch2,
        ]);
        $pipelineEpoch2Aware = new AuthorityIngestPipeline($resolverWithEpoch2, $this->certResolver());

        // Coba genesis LANGSUNG di epoch 2 tanpa root-rotate penghubung dari epoch 1.
        $cert = $this->resellerCert('reseller-epoch2', 40, 5, 2, [4, 5, 6]);
        $event = $this->certIssueEvent('ae-epoch2-direct', 1, null, $cert, 'reseller', 2, [4, 5, 6]);

        $result = $pipelineEpoch2Aware->ingest($event);

        $this->assertSame(IngestOutcome::Invalid, $result->outcome);
        $this->assertStringContainsString('epoch', $result->reason);
    }

    // --- G2 #9: rollback local store memicu high-water alarm ---

    public function test_g2_9_checkpoint_rollback_memicu_alarm(): void
    {
        $this->bootstrapResellerCert();
        $payload1 = $this->licensePayload(LicensePayload::TYPE_ISSUE, 'lic-1');
        $event1 = $this->issuerEvent(10, 'reseller-1', 1, null, IssuerEvent::ACTION_ISSUE, 1, $payload1);
        $this->issuerPipeline->ingest($event1);

        $builder = new CheckpointBuilder;
        $snapshotAtSeq1 = $builder->snapshot(5000);
        $builder->persistSigned($snapshotAtSeq1, 'reseller-1', 'dummy-signature');

        // Simulasikan store "mundur": checkpoint baru dibangun SEBELUM event1 masuk
        // (mis. dari backup lama) -> head issuer_1 nol/tak ada, padahal checkpoint
        // tersimpan sudah punya sequence 1.
        $rolledBackSnapshot = ['generated_at' => 6000, 'issuer_heads' => [], 'authority_heads' => $snapshotAtSeq1['authority_heads'], 'merkle_root_of_events' => 'irrelevant'];

        $this->expectException(RollbackDetectedException::class);
        $builder->persistSigned($rolledBackSnapshot, 'reseller-1', 'dummy-signature-2');
    }

    // --- G2 #10: rebuild state dari genesis sama dengan materialized cache ---

    public function test_g2_10_rebuild_dari_genesis_sama_dengan_cache_incremental(): void
    {
        $this->bootstrapResellerCert();
        $payload1 = $this->licensePayload(LicensePayload::TYPE_ISSUE, 'lic-1');
        $event1 = $this->issuerEvent(10, 'reseller-1', 1, null, IssuerEvent::ACTION_ISSUE, 1, $payload1);
        $payload2 = $this->licensePayload(LicensePayload::TYPE_RENEW, 'lic-1', replaces: $payload1->commitment(), salt: 'bb');
        $event2 = $this->issuerEvent(10, 'reseller-1', 2, $event1->eventHash(), IssuerEvent::ACTION_RENEW, 1, $payload2, replaces: $payload1->commitment());

        $updater = new EntitlementCacheUpdater;
        $payloads = [$payload1->commitment() => $payload1, $payload2->commitment() => $payload2];

        // Path INKREMENTAL: recompute setelah tiap event masuk.
        $this->issuerPipeline->ingest($event1);
        $incrementalAfter1 = $updater->recompute('lic-1', $payloads, 9000);
        $this->issuerPipeline->ingest($event2);
        $incrementalFinal = $updater->recompute('lic-1', $payloads, 9000);

        // Path REBUILD: hapus cache, recompute SEKALI dari seluruh store (semua event sudah ada).
        EntitlementCacheRecord::query()->delete();
        $rebuilt = $updater->recompute('lic-1', $payloads, 9000);

        $this->assertSame($incrementalFinal->state, $rebuilt->state);
        $this->assertSame($incrementalFinal->effective_expiry, $rebuilt->effective_expiry);
        $this->assertSame($incrementalFinal->node_pubkey, $rebuilt->node_pubkey);
    }

    // --- Broadcast entitlement: kabari perubahan, bukan tiap panggilan ------

    /**
     * `recompute()` dijalankan ulang untuk SETIAP event yang masuk. Kalau ia
     * memancarkan tanpa syarat, satu sesi catch-up yang menelan ratusan event
     * mengirim ratusan broadcast "tak ada yang berubah" — dan tiap broadcast
     * membuat tiap tab browser memanggil server lagi.
     */
    public function test_broadcast_hanya_saat_entitlement_benar_benar_berubah(): void
    {
        $this->bootstrapResellerCert();
        $payload = $this->licensePayload(LicensePayload::TYPE_ISSUE, 'lic-kabar');
        $event = $this->issuerEvent(10, 'reseller-1', 1, null, IssuerEvent::ACTION_ISSUE, 1, $payload);
        $this->issuerPipeline->ingest($event);

        $updater = new EntitlementCacheUpdater;
        $payloads = [$payload->commitment() => $payload];

        Event::fake([EntitlementChanged::class]);

        // Pertama kali: baris lahir — itu perubahan.
        $updater->recompute('lic-kabar', $payloads, 9000);
        Event::assertDispatched(EntitlementChanged::class, 1);

        // Dua panggilan berikutnya menghasilkan keadaan yang persis sama.
        $updater->recompute('lic-kabar', $payloads, 9000);
        $updater->recompute('lic-kabar', $payloads, 9000);
        Event::assertDispatched(EntitlementChanged::class, 1);
    }

    public function test_broadcast_menyala_lagi_saat_state_berpindah(): void
    {
        $this->bootstrapResellerCert();
        $payload = $this->licensePayload(LicensePayload::TYPE_ISSUE, 'lic-pindah');
        $event = $this->issuerEvent(10, 'reseller-1', 1, null, IssuerEvent::ACTION_ISSUE, 1, $payload);
        $this->issuerPipeline->ingest($event);

        $updater = new EntitlementCacheUpdater;
        $payloads = [$payload->commitment() => $payload];
        $updater->recompute('lic-pindah', $payloads, 9000);

        // Keadaan bergeser di luar updater (meniru hasil fold yang berubah karena
        // event baru), lalu recompute mengembalikannya — harus dikabari.
        EntitlementCacheRecord::query()->where('license_id', 'lic-pindah')->update(['state' => 'revoked']);

        Event::fake([EntitlementChanged::class]);
        $updater->recompute('lic-pindah', $payloads, 9000);

        Event::assertDispatched(EntitlementChanged::class, 1);
    }
}
