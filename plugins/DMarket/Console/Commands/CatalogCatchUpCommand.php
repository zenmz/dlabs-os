<?php

namespace App\Plugins\DMarket\Console\Commands;

use App\Console\Commands\Concerns\ResolvesFeedBootstrapMembers;
use App\Licensing\DomainSeparation;
use App\Plugins\DMarket\Catalog\CatalogIngestPipeline;
use App\Plugins\DMarket\Catalog\CatalogTopic;
use App\Plugins\DMarket\Catalog\CatalogWireCodec;
use App\Plugins\DMarket\Package\PackageIngestPipeline;
use App\Plugins\DMarket\Package\PackageRelease;
use App\Plugins\DMarket\Package\PackageWireCodec;
use App\Services\P2pService;
use Illuminate\Console\Command;

/** Bootstrap members are required (known contacts or --peer): subscribing with none leaves the node an island; also ingests package envelopes on the same feed. */
class CatalogCatchUpCommand extends Command
{
    use ResolvesFeedBootstrapMembers;

    protected $signature = 'catalog:catch-up
        {--peer=* : explicit bootstrap peer endpoint_id (repeatable) — default: all known contacts}';

    protected $description = 'Subscribe and pull MarketStore forest events missing from the local store via the kernel feed() inventory';

    public function handle(P2pService $p2p, CatalogIngestPipeline $pipeline, PackageIngestPipeline $packages): int
    {
        $feedId = CatalogTopic::feedId(DomainSeparation::NETWORK_ID);
        $members = $this->resolveFeedBootstrapMembers($p2p, $this->option('peer'));
        $p2p->feedSubscribe($feedId, $members);

        $inventory = $p2p->feedInventory($feedId);
        $now = time();

        $counts = ['valid' => 0, 'quarantined' => 0, 'duplicate' => 0, 'invalid' => 0];

        foreach ($inventory as $item) {
            $eventId = $item['event_id'] ?? null;
            if ($eventId === null) {
                continue;
            }

            $full = $p2p->feedGet($feedId, $eventId);
            $frame = is_array($full['payload'] ?? null) ? $full['payload'] : [];
            $decoded = CatalogWireCodec::decodeEnvelope($frame);

            if ($decoded !== null) {
                $result = is_array($decoded)
                    ? $pipeline->ingestOffer($decoded['offer'], $decoded['binding'], $now)
                    : $pipeline->ingestProduct($decoded, $now);
            } else {
                // Package envelopes share the catalog feed (no second topic).
                $package = PackageWireCodec::decodeEnvelope($frame);

                if ($package === null) {
                    continue;
                }

                $result = $package instanceof PackageRelease
                    ? $packages->ingestRelease($package, $now)
                    : $packages->ingestWithdrawal($package, $now);
            }

            $counts[$result->outcome->value] = ($counts[$result->outcome->value] ?? 0) + 1;
        }

        $pipeline->reprocessQuarantine($now);
        $packages->reprocessQuarantine($now);

        $this->info(sprintf(
            'Catch-up katalog selesai: %d valid, %d quarantined, %d duplicate, %d invalid (dari %d inventory).',
            $counts['valid'], $counts['quarantined'], $counts['duplicate'], $counts['invalid'], count($inventory),
        ));

        return self::SUCCESS;
    }
}
