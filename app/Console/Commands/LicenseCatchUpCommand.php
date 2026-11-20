<?php

namespace App\Console\Commands;

use App\Console\Commands\Concerns\ResolvesFeedBootstrapMembers;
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
use App\Services\P2pService;
use Illuminate\Console\Command;

/** Second trigger into the same ingest pipelines as LicenseFeedIngestListener; ingest() dedupes by hash. */
class LicenseCatchUpCommand extends Command
{
    use ResolvesFeedBootstrapMembers;

    protected $signature = 'license:catch-up
        {--peer=* : explicit bootstrap peer endpoint_id (repeatable) — default: all known contacts}';

    protected $description = 'Pull LicenseChain forest events missing from the local store via the kernel feed() inventory';

    public function handle(
        P2pService $p2p,
        LicenseIngestPipeline $issuerPipeline,
        AuthorityIngestPipeline $authorityPipeline,
        LicenseStore $store,
        EntitlementRefresher $refresher,
    ): int {
        // Append alone does not subscribe; without it cross-host gossip never runs.
        $feedId = LicenseTopic::feedId(DomainSeparation::NETWORK_ID);
        $members = $this->resolveFeedBootstrapMembers($p2p, $this->option('peer'));
        $p2p->feedSubscribe($feedId, $members);

        $inventory = $p2p->feedInventory($feedId);

        $counts = ['valid' => 0, 'quarantined' => 0, 'duplicate' => 0, 'invalid' => 0];
        $results = [];

        foreach ($inventory as $item) {
            $eventId = $item['event_id'] ?? null;
            if ($eventId === null) {
                continue;
            }

            $full = $p2p->feedGet($feedId, $eventId);
            $envelope = WireCodec::decodeEnvelope(is_array($full['payload'] ?? null) ? $full['payload'] : []);
            if ($envelope === null) {
                continue;
            }

            $result = match (true) {
                $envelope instanceof IssuerEvent => $issuerPipeline->ingest($envelope),
                $envelope instanceof AuthorityEvent => $authorityPipeline->ingest($envelope),
            };

            $counts[$result->outcome->value] = ($counts[$result->outcome->value] ?? 0) + 1;
            $results[] = $result;
        }

        $released = $store->reprocessQuarantine();

        $refresher->refresh(IngestResult::validHashes([...$results, ...$released]), time());

        $this->info(sprintf(
            'Catch-up done: %d valid, %d quarantined, %d duplicate, %d invalid (from %d inventory).',
            $counts['valid'], $counts['quarantined'], $counts['duplicate'], $counts['invalid'], count($inventory),
        ));

        return self::SUCCESS;
    }
}
