<?php

namespace DLabs\DMarketLicensingKit\Issuance;

use App\Licensing\Cert\RootPolicy;
use App\Licensing\DomainSeparation;
use App\Licensing\Governance\AuthorityEvent;
use App\Licensing\Store\AuthorityIngestPipeline;
use App\Licensing\Store\IngestOutcome;
use App\Licensing\Store\LicenseTopic;
use App\Licensing\Store\Models\StoredAuthorityEvent;
use App\Licensing\Store\WireCodec;
use App\Services\P2pService;
use RuntimeException;

/**
 * Langkah 2 ceremony root (dipanggil `DMarketAdmin`, mis.
 * `governance:root:aggregate-publish`): tempel `root_signatures` yang sudah
 * lolos `RootCeremonyAggregator::aggregate()` ke event yang di-draft
 * `RootCeremonyDraft`, verifikasi threshold, lalu jalur sama
 * ingest+broadcast+markPublished dgn service lain.
 *
 * KOREKSI (bug WS4 kelas sama `catalog:catch-up`/`license:catch-up`):
 * `feedAppend()` SENDIRI tak men-subscribe node ke topic gossip feed_id
 * (lihat docblock `CatalogPublishService`/`daemons/p2p/src/feed.rs::feed_append`)
 * — tanpa `feedSubscribe()` node ini tak pernah jadi peer sync bagi buyer yang
 * catch-up governance forest. Dipanggil SEBELUM tiap append (idempoten di kernel).
 */
final class RootCeremonyPublisher
{
    public function __construct(
        private readonly P2pService $p2p,
        private readonly AuthorityIngestPipeline $authorityPipeline,
        private readonly IssuanceJournal $journal,
    ) {}

    /** @param array<int, array{key_id: string, signature: string}> $rootSignatures sudah lolos RootCeremonyAggregator::aggregate() */
    public function publish(string $requestId, array $rootSignatures, RootPolicy $policyAtEpoch): AuthorityEvent
    {
        $entry = $this->journal->find($requestId);
        if ($entry === null) {
            throw new RuntimeException("Journal request {$requestId} tidak ditemukan — draft dulu via RootCeremonyDraft::draft().");
        }

        if ($entry->status === 'published') {
            $stored = StoredAuthorityEvent::query()->find($entry->event_hash);
            if ($stored === null) {
                throw new RuntimeException("Journal {$requestId} berstatus published tapi event {$entry->event_hash} hilang dari store lokal.");
            }

            return $stored->toAuthorityEvent();
        }

        $unsigned = AuthorityEventBuilder::fromUnsignedPayload($entry->unsigned_payload['event']);

        if (! $policyAtEpoch->verifyThresholdSignatures($rootSignatures, $unsigned->signingBytes())) {
            throw new RuntimeException("Threshold root signature kurang/tidak valid utk request {$requestId} — ceremony belum lengkap.");
        }

        $signedEvent = AuthorityEventBuilder::withRootSignatures($unsigned, $rootSignatures);

        $result = $this->authorityPipeline->ingest($signedEvent);
        if ($result->outcome === IngestOutcome::Invalid) {
            throw new RuntimeException("AuthorityEvent root-ceremony request {$requestId} ditolak pipeline ingest lokal: {$result->reason}");
        }
        if ($result->outcome === IngestOutcome::Quarantined) {
            throw new RuntimeException("AuthorityEvent root-ceremony request {$requestId} di-quarantine pipeline ingest lokal (missing_refs: {$result->reason}).");
        }

        $feedId = LicenseTopic::feedId(DomainSeparation::NETWORK_ID);
        $this->p2p->feedSubscribe($feedId);
        $this->p2p->feedAppend($feedId, LicenseTopic::APP, WireCodec::encodeAuthorityEvent($signedEvent));

        $this->journal->markPublished($requestId);

        return $signedEvent;
    }
}
