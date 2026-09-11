<?php

namespace App\Listeners;

use App\Events\P2pInboundEvent;
use App\Marketplace\Listing\ListingTopic;
use App\Marketplace\Listing\ListingWireCodec;
use App\Marketplace\Reputation\ReputationWireCodec;
use App\Marketplace\Store\ListingIngestPipeline;
use App\Marketplace\Store\MerchantSubscriptions;
use App\Marketplace\Store\ReputationIngestPipeline;

/**
 * Sisi ingest listing marketplace: tangkap SSE `type=feed` dari daemon (via
 * `p2p:listen`), verifikasi, lalu persist — pola sama `CatalogFeedIngestListener`.
 *
 * Bedanya satu hal yang menentukan: katalog lisensi punya SATU feed global,
 * sedangkan marketplace punya feed per-penjual. Jadi pencocokan `feed_id`
 * dilakukan terhadap daftar penjual yang diikuti — frame dari feed yang tak
 * diikuti diabaikan tanpa disentuh sama sekali.
 */
class ListingFeedIngestListener
{
    public function __construct(
        private readonly ListingIngestPipeline $pipeline,
        private readonly MerchantSubscriptions $subscriptions,
        private readonly ReputationIngestPipeline $receipts,
    ) {}

    public function handle(P2pInboundEvent $event): void
    {
        $frame = $event->payload;

        if (($frame['type'] ?? null) !== 'feed') {
            return;
        }
        if (($frame['app'] ?? null) !== ListingTopic::APP) {
            return;
        }

        $feedId = (string) ($frame['feed_id'] ?? '');
        if (! array_key_exists($feedId, $this->subscriptions->followedFeedIds())) {
            return;
        }

        $raw = base64_decode((string) ($frame['payload'] ?? ''), true);
        $decoded = $raw === false ? null : json_decode($raw, true);
        if (! is_array($decoded)) {
            return;
        }

        $now = time();

        // Satu feed, beberapa jenis objek — amplop `kind` memang dirancang begitu
        // sejak M1. Kesaksian transaksi (M4) ikut jalan yang sama, jadi kernel tak
        // perlu topic kedua.
        if ($receipt = ReputationWireCodec::decode($decoded)) {
            $this->receipts->ingest($receipt, $now);

            return;
        }

        $listing = ListingWireCodec::decode($decoded);
        if ($listing === null) {
            return;
        }

        $this->pipeline->ingest($listing, $now);
    }
}
