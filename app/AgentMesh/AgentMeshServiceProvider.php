<?php

namespace App\AgentMesh;

use App\AgentMesh\Answering\ModelAnswers;
use App\AgentMesh\Answering\ScopedTokens;
use App\AgentMesh\Audit\AgentAuditLog;
use App\AgentMesh\Console\AgentAnnounceCommand;
use App\AgentMesh\Console\AgentSweepCommand;
use App\AgentMesh\Contracts\FocusState;
use App\AgentMesh\Events\AgentResultReceived;
use App\AgentMesh\Events\RosterChanged;
use App\AgentMesh\Events\ThreadClosed;
use App\AgentMesh\Inbound\ApprovalQueue;
use App\AgentMesh\Inbound\InboundRequests;
use App\AgentMesh\Inbound\ReplySender;
use App\AgentMesh\Listeners\AnnounceCardsOnRosterChange;
use App\AgentMesh\Listeners\CloseHeldTurns;
use App\AgentMesh\Listeners\HandleAgentCard;
use App\AgentMesh\Listeners\HandleAgentReply;
use App\AgentMesh\Listeners\HandleAgentRequest;
use App\AgentMesh\Listeners\HandleRosterMessage;
use App\AgentMesh\Listeners\HandleTaskMessage;
use App\AgentMesh\Listeners\HandleThreadMessage;
use App\AgentMesh\Listeners\RecordThreadReply;
use App\AgentMesh\Listeners\ReportCoreTodoStatus;
use App\AgentMesh\Listeners\RevokeScopedTokensOnRosterChange;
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
use App\AgentMesh\Presence\PeerPresence;
use App\AgentMesh\Presence\PresenceFocus;
use App\AgentMesh\Presence\PresenceService;
use App\AgentMesh\Registry\AgentCard;
use App\AgentMesh\Registry\AgentRegistry;
use App\AgentMesh\Registry\Capability;
use App\AgentMesh\Roster\ProjectRoster;
use App\AgentMesh\Schedule\ScheduleSources;
use App\AgentMesh\Sweeper\AgentMeshSweeper;
use App\AgentMesh\Tasks\TaskInbox;
use App\AgentMesh\Threads\AgentThreads;
use App\AgentMesh\Threads\ThreadMaterials;
use App\Events\P2pInboundEvent;
use App\Models\WorkspaceTask;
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
        $this->app->singleton(AgentThreads::class);
        $this->app->singleton(RepoBindings::class);
        $this->app->singleton(AgentMeshSweeper::class);
        $this->app->singleton(TaskInbox::class);
        $this->app->singleton(PresenceService::class);
        $this->app->singleton(PeerPresence::class);
        $this->app->singleton(ScheduleSources::class);
        $this->app->singleton(ScopedTokens::class);
        $this->app->singleton(ModelAnswers::class);
        if (! $this->app->bound(FocusState::class)) {
            $this->app->singleton(FocusState::class, PresenceFocus::class);
        }
        $this->app->singleton(ThreadMaterials::class);
    }

    public function boot(): void
    {
        $this->app->make(ScheduleSources::class)->register('core.tasks', 'Tasks', fn (string $from, string $to) => WorkspaceTask::query()
            ->whereNotNull('due_date')
            ->whereBetween('due_date', [substr($from, 0, 10), substr($to, 0, 10)])
            ->orderBy('due_date')->limit(ScheduleSources::ITEMS_MAX)->get()
            ->map(fn (WorkspaceTask $task) => [
                'ref' => 'workspace-task:'.$task->id,
                'title' => (string) $task->title,
                'all_day' => true,
                'due_date' => $task->due_date->toDateString(),
                'status' => (string) $task->status,
                'open_intent' => ['slug' => 'core.tasks', 'args' => ['task' => $task->id]],
            ]));

        $this->app->make(AgentRegistry::class)->register(new AgentCard('core', 'Core', [
            new Capability('core.presence', 'read', false, 'Presence of this node owner: online, away, busy, or focus.', [], function () {
                $state = app(PresenceService::class)->current();

                return ['text' => $state, 'data' => ['presence' => $state]];
            }),
        ]));

        Event::listen(P2pInboundEvent::class, HandleRosterMessage::class);
        Event::listen(P2pInboundEvent::class, HandleAgentCard::class);
        Event::listen(P2pInboundEvent::class, HandleAgentReply::class);
        Event::listen(P2pInboundEvent::class, HandleAgentRequest::class);
        Event::listen(P2pInboundEvent::class, HandleThreadMessage::class);
        Event::listen(P2pInboundEvent::class, HandleTaskMessage::class);
        WorkspaceTask::updated(fn (WorkspaceTask $card) => app(ReportCoreTodoStatus::class)($card));
        Event::listen(AgentResultReceived::class, RecordThreadReply::class);
        Event::listen(ThreadClosed::class, CloseHeldTurns::class);
        Event::listen(RosterChanged::class, AnnounceCardsOnRosterChange::class);
        Event::listen(RosterChanged::class, RevokeScopedTokensOnRosterChange::class);

        $this->loadRoutesFrom(__DIR__.'/routes.php');
        $this->loadRoutesFrom(__DIR__.'/routes_mcp.php');

        if ($this->app->runningInConsole()) {
            $this->commands([AgentAnnounceCommand::class, AgentSweepCommand::class]);
        }
    }
}
