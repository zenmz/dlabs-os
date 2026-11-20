<?php

use App\AgentMesh\AgentMeshServiceProvider;
use App\AgentMesh\Answering\ModelAnswers;
use App\AgentMesh\Answering\ScopedCall;
use App\AgentMesh\Answering\ScopedTokens;
use App\AgentMesh\Contracts\IsolatedAnswerer;
use App\AgentMesh\Policy\AnswererUnavailable;
use App\AgentMesh\ProjectRef;
use App\AgentMesh\Registry\AgentCall;
use App\AgentMesh\Registry\AgentCard;
use App\AgentMesh\Registry\AgentRegistry;
use App\AgentMesh\Registry\Caller;
use App\AgentMesh\Registry\Capability;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;

const AGENT_MESH_MDL_PEER = 'c0000000000000000000000000000000000000000000000000000000000000c0';

class AgentMeshScopedProbeTool extends Tool
{
    protected string $name = 'scoped_probe';

    protected string $description = 'Returns the scope it runs in.';

    public function handle(Request $request): Response
    {
        $call = app(ScopedCall::class);

        return Response::text($call->sender.'|'.$call->project->uid.'|'.$call->repoPath);
    }
}

beforeEach(function () {
    app()->register(AgentMeshServiceProvider::class);
    app(AgentRegistry::class)->register(new AgentCard('tracker', 'Tracker', [
        new Capability('tracker.summary', 'read', true, 'x', [], fn () => [], [AgentMeshScopedProbeTool::class]),
        new Capability('tracker.plain', 'read', true, 'x', [], fn () => []),
    ]));
    $GLOBALS['agentMeshMdlCalls'] = [];
    app()->instance(IsolatedAnswerer::class, new class implements IsolatedAnswerer
    {
        public function answer(string $sessionKey, string $question, array $context): array
        {
            $GLOBALS['agentMeshMdlCalls'][] = compact('sessionKey', 'question', 'context');

            return ['text' => 'ok', 'cost' => 0.01];
        }
    });
});

function agentMeshMdlCall(string $capability, ?string $thread = null): AgentCall
{
    $cap = app(AgentRegistry::class)->capability($capability);

    return new AgentCall($cap, ['_repo_path' => '/work/app'], Caller::peer(AGENT_MESH_MDL_PEER, new ProjectRef('tracker', 'p-9', AGENT_MESH_MDL_PEER), $thread), 'corr-'.uniqid(), 'What changed?');
}

it('answers through the bound answerer with a scoped token only for capabilities with tools', function () {
    $answers = app(ModelAnswers::class);
    expect($answers->answer(agentMeshMdlCall('tracker.summary'), 'Only project p-9.'))->toBe(['text' => 'ok', 'cost' => 0.01])
        ->and($answers->answer(agentMeshMdlCall('tracker.plain'), 'x'))->toBe(['text' => 'ok', 'cost' => 0.01]);

    [$withTools, $plain] = $GLOBALS['agentMeshMdlCalls'];
    expect($withTools['context']['mcp']['url'])->toEndWith('/mcp/agent')
        ->and($withTools['context']['scope'])->toBe('Only project p-9.')
        ->and($withTools['question'])->toBe('What changed?')
        ->and($plain['context'])->not->toHaveKey('mcp');
});

it('reuses one token per session and scope, so the model keeps one MCP connection', function () {
    $answers = app(ModelAnswers::class);
    $answers->answer(agentMeshMdlCall('tracker.summary'), 's');
    $answers->answer(agentMeshMdlCall('tracker.summary'), 's');
    $answers->answer(agentMeshMdlCall('tracker.summary', 'thread-abcdef12'), 's');

    $tokens = array_map(fn ($c) => $c['context']['mcp']['token'], $GLOBALS['agentMeshMdlCalls']);
    expect($tokens[0])->toBe($tokens[1])->and($tokens[2])->not->toBe($tokens[0]);
});

it('throws AnswererUnavailable when no answerer is bound', function () {
    app()->offsetUnset(IsolatedAnswerer::class);

    app(ModelAnswers::class)->answer(agentMeshMdlCall('tracker.summary'), 's');
})->throws(AnswererUnavailable::class);

it('serves only the capability tools on /mcp/agent, scoped to the token', function () {
    $token = app(ScopedTokens::class)->issue('agent:k', new ScopedCall('tracker.summary', AGENT_MESH_MDL_PEER, new ProjectRef('tracker', 'p-9', AGENT_MESH_MDL_PEER), null, '/work/app'));
    $rpc = fn (string $method, array $params = []) => $this->withToken($token)->postJson('/mcp/agent', ['jsonrpc' => '2.0', 'id' => 1, 'method' => $method, 'params' => $params]);

    $list = $rpc('tools/list');
    expect(array_column($list->json('result.tools'), 'name'))->toBe(['scoped_probe']);

    $call = $rpc('tools/call', ['name' => 'scoped_probe', 'arguments' => (object) []]);
    expect($call->json('result.content.0.text'))->toBe(AGENT_MESH_MDL_PEER.'|p-9|/work/app');

    $this->withToken('wrong')->postJson('/mcp/agent', ['jsonrpc' => '2.0', 'id' => 1, 'method' => 'tools/list'])->assertStatus(401);
    $this->travel(31)->minutes();
    $rpc('tools/list')->assertStatus(401);
});
