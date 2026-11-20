<?php

use App\AgentMesh\Answering\PeerProvenance;
use App\AgentMesh\Contracts\TurnTaint;
use App\Mcp\Servers\DlabsServer;
use App\Mcp\Tools\DesktopSetBackgroundTool;
use App\Mcp\Tools\DesktopSetThemeTool;
use App\Mcp\Tools\P2pConnectPairingTool;
use App\Mcp\Tools\SystemRestartDaemonTool;
use App\Mcp\Tools\TaskCreateTool;
use App\Mcp\Tools\TaskDelegateTool;
use App\Mcp\Tools\TaskListTool;
use App\Mcp\Tools\WidgetSetPositionTool;
use App\Mcp\Tools\WorkflowCreateTool;
use App\Mcp\Tools\WorkflowListTool;
use App\Models\Setting;
use App\Models\WorkspaceTask;
use App\Models\WorkspaceWorkflow;
use Illuminate\Http\Request as HttpRequest;
use Illuminate\Support\Str;
use Laravel\Mcp\Request;
use Laravel\Mcp\Server\Tool;
use Laravel\Mcp\Server\Tools\Annotations\IsReadOnly;

function mcpGateTaint(bool $tainted): object
{
    $taint = new class($tainted) implements TurnTaint
    {
        public function tracked(): bool
        {
            return true;
        }

        public bool $marked = false;

        public function __construct(public bool $value) {}

        public function tainted(): bool
        {
            return $this->value;
        }

        public function markTainted(): void
        {
            $this->marked = true;
        }
    };
    app()->instance(TurnTaint::class, $taint);

    return $taint;
}

function mcpGateOfferedTools(): array
{
    return DlabsServer::offeredTools();
}

it('offers only read-only tools and tools that apply the peer-data rules in a chat that holds member data', function () {
    mcpGateTaint(true);
    $offered = mcpGateOfferedTools();

    expect($offered)->toContain(TaskListTool::class, WorkflowListTool::class, TaskCreateTool::class, WorkflowCreateTool::class)
        ->not->toContain(DesktopSetBackgroundTool::class)->not->toContain(DesktopSetThemeTool::class)
        ->not->toContain(P2pConnectPairingTool::class)->not->toContain(SystemRestartDaemonTool::class)
        ->not->toContain(TaskDelegateTool::class)->not->toContain(WidgetSetPositionTool::class);

    mcpGateTaint(false);
    expect(mcpGateOfferedTools())->toContain(DesktopSetBackgroundTool::class, SystemRestartDaemonTool::class);
});

it('hides an unannotated plugin tool and keeps one marked read-only, also through a base class', function () {
    $writer = new class extends Tool {};
    $reader = new #[IsReadOnly] class extends Tool {};

    expect(DlabsServer::allowedWithPeerData($writer::class))->toBeFalse()
        ->and(DlabsServer::allowedWithPeerData($reader::class))->toBeTrue()
        ->and(DlabsServer::allowedWithPeerData((new class extends DesktopSetBackgroundTool {})::class))->toBeFalse();
});

it('stamps tasks and workflows written over MCP from a marked chat, and their readers mark the next chat', function () {
    mcpGateTaint(true);
    app()->instance('request', HttpRequest::create('/mcp/dlabs', 'POST'));
    $task = WorkspaceTask::create(['title' => 'Written with peer data', 'status' => 'todo', 'priority' => 'low']);
    $workflow = WorkspaceWorkflow::create(['uuid' => (string) Str::uuid(), 'title' => 'Plan', 'status' => 'active', 'steps' => [], 'context' => ['a' => 1]]);
    expect(PeerProvenance::carries($task))->toBeTrue()->and(PeerProvenance::carries($workflow))->toBeTrue()
        ->and($workflow->context['a'])->toBe(1);

    app()->instance('request', HttpRequest::create('/api/tasks', 'POST'));
    $ui = WorkspaceTask::create(['title' => 'From the UI', 'status' => 'todo', 'priority' => 'low']);
    expect(PeerProvenance::carries($ui))->toBeFalse();

    $reader = mcpGateTaint(false);
    app(TaskListTool::class)->handle(new Request([]));
    expect($reader->marked)->toBeTrue();

    $reader = mcpGateTaint(false);
    app(WorkflowListTool::class)->handle(new Request([]));
    expect($reader->marked)->toBeTrue();
});

it('lets set_background use only wallpaper image hosts or this server, and never from a marked chat', function () {
    mcpGateTaint(false);
    $tool = app(DesktopSetBackgroundTool::class);

    expect($tool->handle(new Request(['url' => 'https://evil.test/x.png?d=secret']))->isError())->toBeTrue()
        ->and($tool->handle(new Request(['url' => 'https://images.unsplash.com.evil.test/x.png']))->isError())->toBeTrue()
        ->and($tool->handle(new Request(['url' => '//evil.test/x.png']))->isError())->toBeTrue()
        ->and($tool->handle(new Request(['url' => 'https://images.unsplash.com/photo-1?w=1920', 'photographer_url' => 'https://evil.test']))->isError())->toBeFalse();
    expect(Setting::where('key', 'desktop_background')->value('value'))->toMatchArray(['full' => 'https://images.unsplash.com/photo-1?w=1920', 'photographer_url' => null]);

    mcpGateTaint(true);
    expect((string) $tool->handle(new Request(['url' => 'https://images.unsplash.com/photo-2']))->content())->toContain('cannot change the desktop');
});
