<?php

namespace App\Listeners;

use App\Events\P2pInboundEvent;
use App\Licensing\Catalog\CatalogIngestPipeline;
use App\Licensing\DomainSeparation;
use App\Licensing\Governance\AuthorityEvent;
use App\Licensing\License\IssuerEvent;
use App\Licensing\Package\PackageIngestPipeline;
use App\Licensing\Store\AuthorityIngestPipeline;
use App\Licensing\Store\EntitlementRefresher;
use App\Licensing\Store\IngestResult;
use App\Licensing\Store\LicenseIngestPipeline;
use App\Licensing\Store\LicenseStore;
use App\Licensing\Store\LicenseTopic;
use App\Licensing\Store\WireCodec;

/**
 * Sisi ingest LicenseChain forest: tangkap SSE `type=feed` dari daemon
 * (via `p2p:listen`, sama jembatan yg dipakai CaptureAgentReply), filter
 * app+feed_id cocok LicenseTopic, decode WireCodec, jalankan lewat
 * pipeline verifikasi Fase 2, lalu reprocess quarantine (unlock berantai
 * kalau event ini kebetulan jadi parent/cert/authz yang dinanti event lain).
 *
 * Saat envelope-nya `AuthorityEvent` (mis. cert-issue) — cert bisa jadi
 * dependency offer/product KATALOG yang di-quarantine (`CatalogVerifier`
 * quarantine kalau `cert:...` belum tiba). Feed katalog & feed lisensi
 * jalan di topic terpisah, jadi kedatangan cert lewat feed LISENSI ini
 * TIDAK memicu `CatalogFeedIngestListener` — makanya kita reprocess
 * quarantine KATALOG di sini juga (kalau tidak, offer bisa nyangkut
 * quarantine selamanya sampai ada event katalog lain tiba / catch-up manual).
 */
class LicenseFeedIngestListener
{
    public function __construct(
        private readonly LicenseIngestPipeline $issuerPipeline,
        private readonly AuthorityIngestPipeline $authorityPipeline,
        private readonly LicenseStore $store,
        private readonly CatalogIngestPipeline $catalogPipeline,
        private readonly PackageIngestPipeline $packagePipeline,
        private readonly EntitlementRefresher $refresher,
    ) {}

    public function handle(P2pInboundEvent $event): void
    {
        $frame = $event->payload;

        if (($frame['type'] ?? null) !== 'feed') {
            return;
        }
        if (($frame['app'] ?? null) !== LicenseTopic::APP) {
            return;
        }
        if (($frame['feed_id'] ?? null) !== LicenseTopic::feedId(DomainSeparation::NETWORK_ID)) {
            return;
        }

        $raw = base64_decode((string) ($frame['payload'] ?? ''), true);
        $decoded = $raw === false ? null : json_decode($raw, true);
        if (! is_array($decoded)) {
            return;
        }

        $envelope = WireCodec::decodeEnvelope($decoded);

        $result = match (true) {
            $envelope instanceof IssuerEvent => $this->issuerPipeline->ingest($envelope),
            $envelope instanceof AuthorityEvent => $this->authorityPipeline->ingest($envelope),
            default => null,
        };

        $released = $this->store->reprocessQuarantine();

        $this->refresher->refresh(
            IngestResult::validHashes([...($result === null ? [] : [$result]), ...$released]),
            time(),
        );

        // Cert governance yang baru tiba bisa membuka gembok offer/product
        // katalog — DAN release package yang menunggu `cert:<release-signer>`
        // (kelas bug sama, lihat CatalogUnlockViaLicenseFeedTest).
        if ($envelope instanceof AuthorityEvent) {
            $now = time();
            $this->catalogPipeline->reprocessQuarantine($now);
            $this->packagePipeline->reprocessQuarantine($now);
        }
    }
}
