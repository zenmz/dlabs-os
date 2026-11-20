<?php

use App\AgentMesh\AgentMeshServiceProvider;
use App\AgentMesh\Answering\ModelAnswers;
use App\AgentMesh\Answering\ScopedCall;
use App\AgentMesh\Answering\ScopedTokens;
use App\AgentMesh\Contracts\IsolatedAnswerer;
use App\AgentMesh\Policy\AnswererUnavailable;
use App\AgentMesh\Policy\ContactOverrides;
use App\AgentMesh\Policy\PrivateProjects;
use App\AgentMesh\ProjectRef;
use App\AgentMesh\Registry\AgentCall;
use App\AgentMesh\Registry\AgentCard;
use App\AgentMesh\Registry\AgentRegistry;
use App\AgentMesh\Registry\Caller;
use App\AgentMesh\Registry\Capability;
use App\AgentMesh\Roster\ProjectRoster;
use App\Services\P2pService;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Http;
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

const AGENT_MESH_MDL_SELF = 'a0000000000000000000000000000000000000000000000000000000000000a0';

beforeEach(function () {
    app()->register(AgentMeshServiceProvider::class);
    config(['p2p.daemon_base' => 'http://p2pd.test', 'services.aichatd.mcp_url' => 'http://127.0.0.1:5758/mcp/dlabs']);
    (new ReflectionProperty(P2pService::class, 'endpointIdCache'))->setValue(null, null);
    Http::preventStrayRequests();
    Http::fake([
        'p2pd.test/identity' => Http::response(['endpoint_id' => AGENT_MESH_MDL_SELF]),
        'p2pd.test/mailbox/send' => Http::response(['ok' => true]),
    ]);
    agentMeshMdlRoster(1, [AGENT_MESH_MDL_SELF, AGENT_MESH_MDL_PEER]);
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

function agentMeshMdlRoster(int $version, array $members): void
{
    app(ProjectRoster::class)->receive(AGENT_MESH_MDL_SELF, [
        'project_ref' => (new ProjectRef('tracker', 'p-9', AGENT_MESH_MDL_SELF))->toArray(), 'version' => $version, 'title' => 'P', 'repo_hint' => null,
        'members' => array_map(fn ($id) => ['endpoint_id' => $id], $members),
    ]);
}

function agentMeshMdlToken(string $sender = AGENT_MESH_MDL_PEER): string
{
    return app(ScopedTokens::class)->issue('agent:k', new ScopedCall('tracker.summary', $sender, new ProjectRef('tracker', 'p-9', AGENT_MESH_MDL_SELF), null, '/work/app'));
}

function agentMeshMdlCall(string $capability, ?string $thread = null): AgentCall
{
    $cap = app(AgentRegistry::class)->capability($capability);

    return new AgentCall($cap, ['_repo_path' => '/work/app'], Caller::peer(AGENT_MESH_MDL_PEER, new ProjectRef('tracker', 'p-9', AGENT_MESH_MDL_SELF), $thread), 'corr-'.uniqid(), 'What changed?');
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
    $token = agentMeshMdlToken();
    $rpc = fn (string $method, array $params = []) => $this->withToken($token)->postJson('/mcp/agent', ['jsonrpc' => '2.0', 'id' => 1, 'method' => $method, 'params' => $params]);

    $list = $rpc('tools/list');
    expect(array_column($list->json('result.tools'), 'name'))->toBe(['scoped_probe']);

    $call = $rpc('tools/call', ['name' => 'scoped_probe', 'arguments' => (object) []]);
    expect($call->json('result.content.0.text'))->toBe(AGENT_MESH_MDL_PEER.'|p-9|/work/app');

    $this->withToken('wrong')->postJson('/mcp/agent', ['jsonrpc' => '2.0', 'id' => 1, 'method' => 'tools/list'])->assertStatus(401);
    $this->travel(31)->minutes();
    $rpc('tools/list')->assertStatus(401);
});

it('stops serving a token once the sender no longer shares the project, and revokes it', function (Closure $unshare) {
    $token = agentMeshMdlToken();
    expect(app(ScopedTokens::class)->resolve($token))->not->toBeNull();

    $unshare();

    expect(app(ScopedTokens::class)->resolve($token))->toBeNull();
    $this->withToken($token)->postJson('/mcp/agent', ['jsonrpc' => '2.0', 'id' => 1, 'method' => 'tools/list'])->assertStatus(401);
})->with([
    'removed from the roster' => [fn () => agentMeshMdlRoster(2, [AGENT_MESH_MDL_SELF])],
    'contact denied' => [fn () => app(ContactOverrides::class)->deny(AGENT_MESH_MDL_PEER)],
    'project made private' => [fn () => app(PrivateProjects::class)->set(new ProjectRef('tracker', 'p-9', AGENT_MESH_MDL_SELF), true)],
]);

it('deletes the token rows on roster removal and contact deny', function () {
    agentMeshMdlToken();
    agentMeshMdlRoster(2, [AGENT_MESH_MDL_SELF]);
    expect(DB::table('agent_scoped_tokens')->count())->toBe(0);

    agentMeshMdlRoster(3, [AGENT_MESH_MDL_SELF, AGENT_MESH_MDL_PEER]);
    agentMeshMdlToken();
    app(ContactOverrides::class)->deny(AGENT_MESH_MDL_PEER);
    expect(DB::table('agent_scoped_tokens')->count())->toBe(0);
});

it('prunes only expired tokens', function () {
    agentMeshMdlToken();
    $this->travel(ScopedTokens::TTL_MINUTES + 1)->minutes();
    $live = agentMeshMdlToken();
    app(ScopedTokens::class)->issue('agent:other', new ScopedCall('tracker.summary', AGENT_MESH_MDL_PEER, new ProjectRef('tracker', 'p-9', AGENT_MESH_MDL_SELF), null, null));

    expect(app(ScopedTokens::class)->prune())->toBe(1)
        ->and(DB::table('agent_scoped_tokens')->count())->toBe(2)
        ->and(app(ScopedTokens::class)->resolve($live))->not->toBeNull();
});

it('gives a capability with scoped tools its own session inside a thread', function () {
    $answers = app(ModelAnswers::class);
    $answers->answer(agentMeshMdlCall('tracker.summary', 'thread-abcdef12'), 's');
    $answers->answer(agentMeshMdlCall('tracker.plain', 'thread-abcdef12'), 's');
    $answers->answer(agentMeshMdlCall('tracker.plain', 'thread-abcdef12'), 's');

    [$tools, $plain, $plainAgain] = array_column($GLOBALS['agentMeshMdlCalls'], 'sessionKey');
    expect($tools)->not->toBe($plain)->and($plain)->toBe($plainAgain);
});

it('serves /mcp/agent on the loopback port of /mcp/dlabs, and refuses a non-loopback config before calling the answerer', function () {
    config(['services.aichatd.mcp_url' => 'http://localhost:8123/mcp/dlabs']);
    expect(ModelAnswers::url())->toBe('http://localhost:8123/mcp/agent');

    config(['services.aichatd.mcp_url' => 'https://os.example.test/mcp/dlabs']);
    expect(fn () => app(ModelAnswers::class)->answer(agentMeshMdlCall('tracker.summary'), 's'))->toThrow(RuntimeException::class)
        ->and($GLOBALS['agentMeshMdlCalls'])->toBe([]);
});
