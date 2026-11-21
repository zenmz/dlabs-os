<?php

use App\AgentMesh\AgentMeshServiceProvider;
use App\AgentMesh\ProjectRef;
use App\AgentMesh\Registry\AgentCard;
use App\AgentMesh\Registry\AgentRegistry;
use App\AgentMesh\Registry\AgentResult;
use App\AgentMesh\Registry\Caller;
use App\AgentMesh\Registry\Capability;
use App\Support\McpToolRegistry;

beforeEach(fn () => app()->register(AgentMeshServiceProvider::class));

function agentMeshCapability(string $id, string $mode = 'read', bool $model = false, ?Closure $handler = null): Capability
{
    return new Capability($id, $mode, $model, 'test', [], $handler ?? fn () => ['text' => 'ok']);
}

it('lists a registered card with each capability and its mode', function () {
    $registry = app(AgentRegistry::class);
    $registry->register(new AgentCard('tracker', 'Tracker', [
        agentMeshCapability('tracker.member_activity', model: true),
        agentMeshCapability('tracker.plant', 'action'),
    ]));

    expect($registry->cards()['tracker']->announced())->toBe([
        'agent' => 'tracker',
        'capabilities' => [
            ['id' => 'tracker.member_activity', 'mode' => 'read', 'model' => true],
            ['id' => 'tracker.plant', 'mode' => 'action', 'model' => false, 'async_max_minutes' => 240],
        ],
    ]);
});

it('answers unavailable for an unknown capability instead of throwing', function () {
    $result = app(AgentRegistry::class)->invoke('missing.thing', [], Caller::owner());

    expect($result->status)->toBe('unavailable')
        ->and($result->corrId)->not->toBe('');
});

it('never exposes capability tools through the core MCP registry', function () {
    app(AgentRegistry::class)->register(new AgentCard('tracker', 'Tracker', [agentMeshCapability('tracker.read')]));

    expect(app(McpToolRegistry::class)->toolClasses())->each->not->toContain('tracker');
});

it('runs a local read and an action with their final statuses', function () {
    $registry = app(AgentRegistry::class);
    $registry->register(new AgentCard('tracker', 'Tracker', [
        agentMeshCapability('tracker.read', handler: fn ($call) => ['echo' => $call->args['x']]),
        agentMeshCapability('tracker.plant', 'action', handler: fn () => 'planted'),
    ]));

    $read = $registry->invoke('tracker.read', ['x' => 7], Caller::owner());
    $action = $registry->invoke('tracker.plant', [], Caller::owner());

    expect($read->status)->toBe('answered')->and($read->result)->toBe(['echo' => 7])
        ->and($action->status)->toBe('done')->and($action->result)->toBe(['text' => 'planted']);
});

it('passes through a pending result from a capability that has to wait', function () {
    $registry = app(AgentRegistry::class);
    $registry->register(new AgentCard('spec', 'Spec', [
        agentMeshCapability('spec.audit_request', 'action', handler: fn ($call) => AgentResult::pending($call->corrId)),
    ]));

    $result = $registry->invoke('spec.audit_request', [], Caller::owner(), 'corr-1');

    expect($result->status)->toBe('pending')->and($result->corrId)->toBe('corr-1');
});

it('turns a throwing handler into failed', function () {
    $registry = app(AgentRegistry::class);
    $registry->register(new AgentCard('tracker', 'Tracker', [
        agentMeshCapability('tracker.read', handler: fn () => throw new RuntimeException('boom')),
    ]));

    expect($registry->invoke('tracker.read', [], Caller::owner())->status)->toBe('failed');
});

it('rejects a capability that belongs to another agent or a malformed id', function () {
    new AgentCard('tracker', 'Tracker', [agentMeshCapability('code.read')]);
})->throws(InvalidArgumentException::class);

it('replaces a card when the same agent registers again', function () {
    $registry = app(AgentRegistry::class);
    $registry->register(new AgentCard('tracker', 'Tracker', [agentMeshCapability('tracker.read')]));
    $registry->register(new AgentCard('tracker', 'Tracker', [agentMeshCapability('tracker.read'), agentMeshCapability('tracker.more')]));

    expect($registry->capability('tracker.more'))->not->toBeNull();
});

it('changes its fingerprint when what peers see changes', function () {
    $registry = app(AgentRegistry::class);
    $registry->register(new AgentCard('tracker', 'Tracker', [agentMeshCapability('tracker.read')]));
    $before = $registry->fingerprint();
    $registry->register(new AgentCard('tracker', 'Tracker', [agentMeshCapability('tracker.read', model: true)]));

    expect($registry->fingerprint())->not->toBe($before);
});

it('runs an owner-only capability for the owner and answers a peer unavailable', function () {
    $registry = app(AgentRegistry::class);
    $registry->register(new AgentCard('tracker', 'Tracker', [
        new Capability('tracker.create_task', 'action', false, 'x', [], fn () => ['summary' => 'made'], ownerOnly: true),
    ]));
    $peer = Caller::peer(str_repeat('b', 64), new ProjectRef('tracker', 'p', str_repeat('a', 64)));

    expect($registry->invoke('tracker.create_task', [], Caller::owner())->status)->toBe('done')
        ->and($registry->invoke('tracker.create_task', [], $peer)->status)->toBe('unavailable')
        ->and($registry->cards()['tracker']->announced()['capabilities'])->toBe([]);
});
