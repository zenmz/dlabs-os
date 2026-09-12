<?php

namespace App\Plugins\DMarket\Listeners;

use App\Events\P2pInboundEvent;
use App\Licensing\DomainSeparation;
use App\Plugins\DMarket\Catalog\CatalogIngestPipeline;
use App\Plugins\DMarket\Catalog\CatalogTopic;
use App\Plugins\DMarket\Catalog\CatalogWireCodec;
use App\Plugins\DMarket\Package\PackageIngestPipeline;
use App\Plugins\DMarket\Package\PackageRelease;
use App\Plugins\DMarket\Package\PackageWireCodec;

/**
 * Sisi ingest MarketStore forest: tangkap SSE `type=feed` dari daemon (via
 * `p2p:listen`, sama jembatan yg dipakai `LicenseFeedIngestListener`), filter
 * app+feed_id cocok `CatalogTopic`, decode `CatalogWireCodec`, jalankan lewat
 * `CatalogIngestPipeline`, lalu reprocess quarantine (unlock berantai kalau
 * event ini kebetulan jadi product/cert yang dinanti offer lain). Mirror
 * persis `LicenseFeedIngestListener` — beda cuma topic & wire codec.
 *
 * Listener ini JUGA menangani `PackageRelease`/`PackageWithdrawal`
 * (`PackageWireCodec`) karena release memakai feed topic yang sama — lihat
 * docblock `PackageWireCodec`. Reprocess quarantine
 * dijalankan untuk KEDUA pipeline supaya release yang menanti produk/cert
 * ikut ter-unlock saat objek yang dinanti tiba.
 */
class CatalogFeedIngestListener
{
    public function __construct(
        private readonly CatalogIngestPipeline $pipeline,
        private readonly PackageIngestPipeline $packages,
    ) {}

    public function handle(P2pInboundEvent $event): void
    {
        $frame = $event->payload;

        if (($frame['type'] ?? null) !== 'feed') {
            return;
        }
        if (($frame['app'] ?? null) !== CatalogTopic::APP) {
            return;
        }
        if (($frame['feed_id'] ?? null) !== CatalogTopic::feedId(DomainSeparation::NETWORK_ID)) {
            return;
        }

        $raw = base64_decode((string) ($frame['payload'] ?? ''), true);
        $decoded = $raw === false ? null : json_decode($raw, true);
        if (! is_array($decoded)) {
            return;
        }

        $now = time();
        $envelope = CatalogWireCodec::decodeEnvelope($decoded);

        if ($envelope !== null) {
            match (true) {
                is_array($envelope) => $this->pipeline->ingestOffer($envelope['offer'], $envelope['binding'], $now),
                default => $this->pipeline->ingestProduct($envelope, $now),
            };
        } else {
            $package = PackageWireCodec::decodeEnvelope($decoded);
            match (true) {
                $package instanceof PackageRelease => $this->packages->ingestRelease($package, $now),
                $package !== null => $this->packages->ingestWithdrawal($package, $now),
                default => null,
            };
        }

        $this->pipeline->reprocessQuarantine($now);
        $this->packages->reprocessQuarantine($now);
    }
}
