<?php

use App\Mcp\Servers\DlabsServer;
use App\Mcp\Tools\DesktopSetBackgroundTool;
use App\Mcp\Tools\P2pConnectPairingTool;
use App\Mcp\Tools\SystemRestartDaemonTool;
use App\Mcp\Tools\TaskDelegateTool;
use App\Mcp\Tools\TaskListTool;
use App\Models\Setting;
use App\Models\WorkspaceTask;
use App\Widgets\AiChat\Mcp\Tools\AskPeerAgentTool;
use App\Widgets\AiChat\Models\AiChatSession;
use App\Widgets\AiChat\Services\AgentTurnTaint;
use Illuminate\Http\Request as HttpRequest;
use Illuminate\Support\Str;
use Laravel\Mcp\Request;

function mcpClientAs(?string $session): void
{
    $request = HttpRequest::create('/mcp/dlabs', 'POST');
    if ($session !== null) {
        $request->headers->set(AgentTurnTaint::HEADER, $session);
    }
    app()->instance('request', $request);
}

it('keeps the full tool set for an MCP client without the assistant session header', function () {
    mcpClientAs(null);

    expect(DlabsServer::offeredTools())->toContain(DesktopSetBackgroundTool::class, SystemRestartDaemonTool::class, TaskDelegateTool::class, TaskListTool::class);
});

it('keeps sends toward peers fail-closed for that client', function () {
    mcpClientAs(null);

    expect((string) app(P2pConnectPairingTool::class)->handle(new Request(['pin_or_token' => '123456']))->content())->toContain('cannot pair')
        ->and((string) app(TaskDelegateTool::class)->handle(new Request(['id' => 1, 'peer' => 'Rina']))->content())->toContain('cannot send tasks');
    config(['agent_mesh.enabled' => false]);
    expect((string) app(AskPeerAgentTool::class)->handle(new Request(['contact' => 'Rina', 'question' => 'x']))->content())->toContain('cannot send questions');
});

it('lets that client change the desktop and write tasks without a peer stamp', function () {
    mcpClientAs(null);

    expect(app(DesktopSetBackgroundTool::class)->handle(new Request(['url' => 'https://images.unsplash.com/photo-9']))->isError())->toBeFalse()
        ->and(Setting::where('key', 'desktop_background')->value('value')['full'])->toBe('https://images.unsplash.com/photo-9');
    $task = WorkspaceTask::create(['title' => 'Owner via Claude Code', 'status' => 'todo', 'priority' => 'low']);
    expect($task->metadata ?? [])->not->toHaveKey('p2p_peer_data');
});

it('applies the full gate when the header names an unknown, contact, or marked session', function (Closure $session) {
    mcpClientAs($session());

    expect(DlabsServer::offeredTools())->toContain(TaskListTool::class)
        ->not->toContain(DesktopSetBackgroundTool::class)->not->toContain(SystemRestartDaemonTool::class);
})->with([
    'unknown' => [fn () => 'never-created'],
    'contact session' => [fn () => 'p2p-agent:abc'],
    'marked chat' => [function () {
        (new AiChatSession)->forceFill(['id' => 'marked-chat', 'claude_session_id' => (string) Str::uuid(), 'started' => true, 'peer_data_at' => now()])->save();

        return 'marked-chat';
    }],
]);

it('keeps the full set for a clean assistant chat', function () {
    AiChatSession::query()->create(['id' => 'clean-chat', 'claude_session_id' => (string) Str::uuid(), 'started' => false]);
    mcpClientAs('clean-chat');

    expect(DlabsServer::offeredTools())->toContain(DesktopSetBackgroundTool::class, SystemRestartDaemonTool::class);
});
