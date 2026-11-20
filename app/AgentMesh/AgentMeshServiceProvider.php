<?php

namespace App\AgentMesh;

use App\AgentMesh\Audit\AgentAuditLog;
use App\AgentMesh\Console\AgentAnnounceCommand;
use App\AgentMesh\Console\AgentSweepCommand;
use App\AgentMesh\Events\RosterChanged;
use App\AgentMesh\Inbound\ApprovalQueue;
use App\AgentMesh\Inbound\InboundRequests;
use App\AgentMesh\Inbound\ReplySender;
use App\AgentMesh\Listeners\AnnounceCardsOnRosterChange;
use App\AgentMesh\Listeners\HandleAgentCard;
use App\AgentMesh\Listeners\HandleAgentReply;
use App\AgentMesh\Listeners\HandleAgentRequest;
use App\AgentMesh\Listeners\HandleRosterMessage;
use App\AgentMesh\Mesh\AgentCardAnnouncer;
use App\AgentMesh\Mesh\AgentMeshClient;
use App\AgentMesh\Mesh\PeerCards;
use App\AgentMesh\Policy\AgentPolicy;
use App\AgentMesh\Policy\ApprovalTokens;
use App\AgentMesh\Policy\ContactOverrides;
use App\AgentMesh\Policy\MeshRateLimits;
use App\AgentMesh\Policy\PolicyGates;
use App\AgentMesh\Policy\PrivateProjects;
use App\AgentMesh\Policy\RepoBindings;
use App\AgentMesh\Registry\AgentRegistry;
use App\AgentMesh\Roster\ProjectRoster;
use App\AgentMesh\Sweeper\AgentMeshSweeper;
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
        $this->app->singleton(PolicyGates::class);
        $this->app->singleton(MeshRateLimits::class);
        $this->app->singleton(AgentPolicy::class);
        $this->app->singleton(ApprovalTokens::class);
        $this->app->singleton(ReplySender::class);
        $this->app->singleton(InboundRequests::class);
        $this->app->singleton(ApprovalQueue::class);
        $this->app->singleton(RepoBindings::class);
        $this->app->singleton(AgentMeshSweeper::class);
    }

    public function boot(): void
    {
        Event::listen(P2pInboundEvent::class, HandleRosterMessage::class);
        Event::listen(P2pInboundEvent::class, HandleAgentCard::class);
        Event::listen(P2pInboundEvent::class, HandleAgentReply::class);
        Event::listen(P2pInboundEvent::class, HandleAgentRequest::class);
        Event::listen(RosterChanged::class, AnnounceCardsOnRosterChange::class);

        $this->loadRoutesFrom(__DIR__.'/routes.php');

        if ($this->app->runningInConsole()) {
            $this->commands([AgentAnnounceCommand::class, AgentSweepCommand::class]);
        }
    }
}
