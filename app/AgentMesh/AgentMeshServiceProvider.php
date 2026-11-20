<?php

namespace App\AgentMesh;

use App\AgentMesh\Audit\AgentAuditLog;
use App\AgentMesh\Console\AgentAnnounceCommand;
use App\AgentMesh\Events\RosterChanged;
use App\AgentMesh\Listeners\AnnounceCardsOnRosterChange;
use App\AgentMesh\Listeners\HandleAgentCard;
use App\AgentMesh\Listeners\HandleAgentReply;
use App\AgentMesh\Listeners\HandleRosterMessage;
use App\AgentMesh\Mesh\AgentCardAnnouncer;
use App\AgentMesh\Mesh\AgentMeshClient;
use App\AgentMesh\Mesh\PeerCards;
use App\AgentMesh\Policy\ContactOverrides;
use App\AgentMesh\Policy\PrivateProjects;
use App\AgentMesh\Registry\AgentRegistry;
use App\AgentMesh\Roster\ProjectRoster;
use App\Events\P2pInboundEvent;
use Illuminate\Support\Facades\Event;
use Illuminate\Support\ServiceProvider;

/** Core agent-mesh contracts; listeners live outside `app/Listeners` so auto-discovery never registers them a second time. */
class AgentMeshServiceProvider extends ServiceProvider
{
    public function register(): void
    {
        $this->app->singleton(ProjectRoster::class);
        $this->app->singleton(AgentAuditLog::class);
        $this->app->singleton(ContactOverrides::class);
        $this->app->singleton(PrivateProjects::class);
        $this->app->singleton(AgentRegistry::class);
        $this->app->singleton(PeerCards::class);
        $this->app->singleton(AgentCardAnnouncer::class);
        $this->app->singleton(AgentMeshClient::class);
    }

    public function boot(): void
    {
        Event::listen(P2pInboundEvent::class, HandleRosterMessage::class);
        Event::listen(P2pInboundEvent::class, HandleAgentCard::class);
        Event::listen(P2pInboundEvent::class, HandleAgentReply::class);
        Event::listen(RosterChanged::class, AnnounceCardsOnRosterChange::class);

        if ($this->app->runningInConsole()) {
            $this->commands([AgentAnnounceCommand::class]);
        }
    }
}
