<?php

namespace App\Console\Commands\Concerns;

use App\Services\P2pService;

/** The daemon ignores bootstrap on later subscribes, so an empty first subscribe isolates the node until restart. */
trait ResolvesFeedBootstrapMembers
{
    /**
     * @param  string[]  $explicitPeers  `--peer` option values (may be empty)
     * @return string[]
     */
    protected function resolveFeedBootstrapMembers(P2pService $p2p, array $explicitPeers): array
    {
        if ($explicitPeers !== []) {
            return $explicitPeers;
        }

        $members = array_values(array_filter(array_map(
            fn (array $contact) => $contact['endpoint_id'] ?? null,
            $p2p->listContacts(),
        )));

        if ($members === []) {
            $this->warn('No known contacts and --peer not given — subscribing to the topic WITHOUT bootstrap peers. If this is the node\'s FIRST subscribe to the topic, sync can fail permanently (the node becomes an "island"). Add contacts first or pass --peer=<endpoint_id>.');
        }

        return $members;
    }
}
