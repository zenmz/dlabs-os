<?php

namespace DLabs\DMarketLicensingKit\Issuance;

use App\Licensing\DomainSeparation;
use App\Licensing\Governance\AuthorityEvent;
use App\Licensing\Governance\CascadeRevoke;
use App\Licensing\Governance\QuotaTopup;
use App\Licensing\Store\AuthorityIngestPipeline;
use App\Licensing\Store\IngestOutcome;
use App\Licensing\Store\LicenseTopic;
use App\Licensing\Store\Models\StoredAuthorityEvent;
use App\Licensing\Store\WireCodec;
use App\Services\P2pService;
use DLabs\DMarketLicensingKit\KeyVault\UnlockedKey;
use Illuminate\Support\Str;
use InvalidArgumentException;
use RuntimeException;

/**
 * Primitif governance signer-authored (topup & cascade-revoke non-`all`) —
 * dipanggil `DMarketAdmin` (bukan langsung operator), pola identik
 * `LicenseIssuanceService` (journal write-ahead -> sign -> ingest lokal ->
 * broadcast -> markPublished).
 *
 * KOREKSI (bug WS4 kelas sama `catalog:catch-up`/`license:catch-up`):
 * `feedAppend()` SENDIRI tak men-subscribe node ke topic gossip feed_id
 * (lihat docblock `CatalogPublishService`/`daemons/p2p/src/feed.rs::feed_append`)
 * — tanpa `feedSubscribe()` node penerbit ini tak pernah jadi peer sync bagi
 * buyer yang catch-up governance forest. Dipanggil SEBELUM tiap append
 * (idempoten di kernel).
 */
final class GovernanceIssuanceService
{
    public function __construct(
        private readonly P2pService $p2p,
        private readonly AuthorityIngestPipeline $authorityPipeline,
        private readonly IssuanceJournal $journal,
    ) {}

    public function topup(
        string $resellerCertId,
        int $additionalQuota,
        string $reasonCode,
        UnlockedKey $adminKey,
        string $adminCertId,
        int $now,
        ?string $requestId = null,
    ): AuthorityEvent {
        $topup = new QuotaTopup((string) Str::uuid(), $resellerCertId, $additionalQuota, $now, $reasonCode);

        $requestId ??= hash('sha256', json_encode([
            'action' => AuthorityEvent::ACTION_QUOTA_TOPUP, 'reseller_cert_id' => $resellerCertId,
            'additional_quota' => $additionalQuota, 'reason_code' => $reasonCode,
            'admin_cert_id' => $adminCertId, 'authority_pubkey' => $adminKey->publicKeyHex,
        ]));

        return $this->publish($requestId, AuthorityEvent::ACTION_QUOTA_TOPUP, $adminCertId, $adminKey, $now, fn () => $topup->toArray());
    }

    public function cascadeRevoke(
        string $resellerCertId,
        string $mode,
        ?int $fromIssueCounter,
        ?array $productScope,
        string $reasonCode,
        UnlockedKey $adminKey,
        string $adminCertId,
        int $now,
        ?string $requestId = null,
    ): AuthorityEvent {
        if ($mode === CascadeRevoke::MODE_ALL) {
            throw new InvalidArgumentException('mode=all wajib root ceremony, pakai governance:root:* — bukan operasi signer-authored tunggal.');
        }

        $cascade = new CascadeRevoke($resellerCertId, $mode, $fromIssueCounter, $productScope, $now, $reasonCode);

        $requestId ??= hash('sha256', json_encode([
            'action' => AuthorityEvent::ACTION_CASCADE_REVOKE, 'reseller_cert_id' => $resellerCertId,
            'mode' => $mode, 'from_issue_counter' => $fromIssueCounter, 'product_scope' => $productScope,
            'reason_code' => $reasonCode, 'admin_cert_id' => $adminCertId,
        ]));

        return $this->publish($requestId, AuthorityEvent::ACTION_CASCADE_REVOKE, $adminCertId, $adminKey, $now, fn () => $cascade->toArray());
    }

    private function publish(string $requestId, string $action, string $authorityId, UnlockedKey $key, int $now, callable $buildPayload): AuthorityEvent
    {
        $existing = $this->journal->find($requestId);

        if ($existing !== null && $existing->status === 'published') {
            $stored = StoredAuthorityEvent::query()->find($existing->event_hash);
            if ($stored === null) {
                throw new RuntimeException("Journal {$requestId} berstatus published tapi event {$existing->event_hash} hilang dari store lokal.");
            }

            return $stored->toAuthorityEvent();
        }

        if ($existing !== null) {
            $event = AuthorityEventBuilder::fromUnsignedPayload($existing->unsigned_payload['event']);
        } else {
            $tip = AuthorityEventBuilder::tipFor($authorityId);
            $rootEpoch = (int) config('licensing.root_policy.epoch', 1);
            $event = AuthorityEventBuilder::buildSignerAuthored($authorityId, $key->publicKeyHex, $tip, $action, $buildPayload(), $rootEpoch, $now);
            $this->journal->remember($requestId, 'authority-event', $action, ['event' => $event->payload()], $event->eventHash());
        }

        $signature = $key->sign($event->signingBytes());
        $signedEvent = AuthorityEventBuilder::withSignature($event, $signature);

        $result = $this->authorityPipeline->ingest($signedEvent);
        if ($result->outcome === IngestOutcome::Invalid) {
            throw new RuntimeException("AuthorityEvent request {$requestId} ditolak pipeline ingest lokal: {$result->reason}");
        }
        if ($result->outcome === IngestOutcome::Quarantined) {
            throw new RuntimeException("AuthorityEvent request {$requestId} di-quarantine pipeline ingest lokal (missing_refs: {$result->reason}).");
        }

        $feedId = LicenseTopic::feedId(DomainSeparation::NETWORK_ID);
        $this->p2p->feedSubscribe($feedId);
        $this->p2p->feedAppend($feedId, LicenseTopic::APP, WireCodec::encodeAuthorityEvent($signedEvent));

        $this->journal->markPublished($requestId);

        return $signedEvent;
    }
}
