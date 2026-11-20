<?php

namespace App\AgentMesh;

use App\AgentMesh\Audit\AgentAuditLog;
use App\AgentMesh\Listeners\HandleRosterMessage;
use App\AgentMesh\Policy\ContactOverrides;
use App\AgentMesh\Policy\PrivateProjects;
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
    }

    public function boot(): void
    {
        Event::listen(P2pInboundEvent::class, HandleRosterMessage::class);
    }
}
