<?php

namespace App\Listeners;

use App\Events\P2pInboundEvent;
use App\Licensing\DomainSeparation;
use App\Licensing\Governance\AuthorityEvent;
use App\Licensing\License\IssuerEvent;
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
 * Cert yang tiba lewat feed ini bisa jadi dependency artefak yang di-quarantine
 * di lapisan lain (offer/product katalog, release package). Feed katalog & feed
 * lisensi jalan di topic terpisah, jadi kedatangan cert di sini TIDAK memicu
 * listener katalog — yang menyambungkannya event `AuthorityEventStored`, bukan
 * pemanggilan langsung: lapisan itu tinggal di paket yang bisa saja tak
 * terpasang.
 */
class LicenseFeedIngestListener
{
    public function __construct(
        private readonly LicenseIngestPipeline $issuerPipeline,
        private readonly AuthorityIngestPipeline $authorityPipeline,
        private readonly LicenseStore $store,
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
    }
}
