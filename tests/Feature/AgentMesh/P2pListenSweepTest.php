<?php

use App\AgentMesh\AgentMeshServiceProvider;
use App\AgentMesh\Sweeper\AgentMeshSweeper;
use App\Console\Commands\P2pListen;
use Illuminate\Console\OutputStyle;
use Symfony\Component\Console\Input\ArrayInput;
use Symfony\Component\Console\Output\NullOutput;

function agentMeshListenSweep(P2pListen $command): void
{
    (new ReflectionMethod($command, 'maybeSweep'))->invoke($command);
}

it('runs the agent mesh sweeper from p2p:listen at most once a minute', function () {
    app()->register(AgentMeshServiceProvider::class);
    $sweeper = Mockery::mock(AgentMeshSweeper::class);
    $sweeper->shouldReceive('tick')->twice()->andReturn([]);
    app()->instance(AgentMeshSweeper::class, $sweeper);
    $command = app(P2pListen::class);
    $command->setOutput(new OutputStyle(new ArrayInput([]), new NullOutput));

    agentMeshListenSweep($command);
    agentMeshListenSweep($command);
    (new ReflectionProperty($command, 'lastSweep'))->setValue($command, microtime(true) - 61);
    agentMeshListenSweep($command);
});

it('keeps listening when a sweep throws', function () {
    app()->register(AgentMeshServiceProvider::class);
    $sweeper = Mockery::mock(AgentMeshSweeper::class);
    $sweeper->shouldReceive('tick')->once()->andThrow(new RuntimeException('db busy'));
    app()->instance(AgentMeshSweeper::class, $sweeper);
    $command = app(P2pListen::class);
    $command->setOutput(new OutputStyle(new ArrayInput([]), new NullOutput));

    agentMeshListenSweep($command);
    expect(true)->toBeTrue();
});

it('does not sweep while the agent mesh provider is not registered', function () {
    // the provider is registered on deployed nodes; drop its binding to stand for a node without it
    app()->offsetUnset(AgentMeshSweeper::class);
    $command = app(P2pListen::class);
    $command->setOutput(new OutputStyle(new ArrayInput([]), new NullOutput));
    agentMeshListenSweep($command);

    expect(app()->bound(AgentMeshSweeper::class))->toBeFalse()
        ->and((new ReflectionProperty($command, 'lastSweep'))->getValue($command))->toBe(0.0);
});
