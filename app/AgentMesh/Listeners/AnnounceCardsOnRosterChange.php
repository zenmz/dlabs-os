<?php

namespace App\AgentMesh\Listeners;

use App\AgentMesh\Events\RosterChanged;
use App\AgentMesh\Mesh\AgentCardAnnouncer;
use App\AgentMesh\Mesh\PeerCards;
use App\AgentMesh\Roster\ProjectRoster;
use App\Services\P2pService;
use Throwable;

/** Runs after the roster is stored; a failure here is reported and never undoes or replays the roster frame. */
class AnnounceCardsOnRosterChange
{
    public function __construct(
        private AgentCardAnnouncer $announcer,
        private ProjectRoster $roster,
        private PeerCards $cards,
        private P2pService $p2p,
    ) {}

    public function handle(RosterChanged $event): void
    {
        try {
            foreach ($event->removed as $endpointId) {
                if ($this->roster->sharedProjects($endpointId) === []) {
                    $this->cards->forget($endpointId);
                }
            }

            $self = $this->p2p->endpointId();
            $recipients = in_array($self, $event->added, true)
                ? array_column($this->roster->membersOf($event->project), 'endpoint_id')
                : $event->added;
            if ($recipients !== [] && $this->roster->isMember($self, $event->project)) {
                $this->announcer->announceTo(array_merge($recipients, [$event->project->creator]));
            }
        } catch (Throwable $e) {
            report($e);
        }
    }
}
