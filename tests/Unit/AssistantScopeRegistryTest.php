<?php

use App\Support\AssistantScopeRegistry;
use Tests\TestCase;

uses(TestCase::class);

it('returns the block of a registered provider', function () {
    $registry = new AssistantScopeRegistry;
    $registry->register('demo', fn (array $ref) => $ref['id'] === 1 ? 'Project one' : null);

    expect($registry->has('demo'))->toBeTrue()
        ->and($registry->context('demo', ['id' => 1]))->toBe(['text' => 'Project one', 'peer_content' => false])
        ->and($registry->context('demo', ['id' => 2]))->toBeNull();
});

it('carries the peer-content flag of a provider', function () {
    $registry = new AssistantScopeRegistry;
    $registry->register('shared', fn () => ['text' => 'Shared project', 'peer_content' => true]);

    expect($registry->context('shared', []))->toBe(['text' => 'Shared project', 'peer_content' => true]);
});

it('hands the focus to the provider', function () {
    $registry = new AssistantScopeRegistry;
    $registry->register('demo', fn (array $ref, array $focus) => 'task '.($focus['task'] ?? '-'));

    expect($registry->context('demo', ['id' => 1], ['task' => 7])['text'])->toBe('task 7')
        ->and($registry->context('demo', ['id' => 1])['text'])->toBe('task -');
});

it('answers null for an unknown provider', function () {
    $registry = new AssistantScopeRegistry;

    expect($registry->has('missing'))->toBeFalse()
        ->and($registry->context('missing', []))->toBeNull();
});

it('treats a failing or empty provider as unknown', function () {
    $registry = new AssistantScopeRegistry;
    $registry->register('boom', fn () => throw new RuntimeException('down'));
    $registry->register('blank', fn () => '   ');
    $registry->register('shapeless', fn () => ['peer_content' => true]);

    expect($registry->context('boom', []))->toBeNull()
        ->and($registry->context('blank', []))->toBeNull()
        ->and($registry->context('shapeless', []))->toBeNull();
});

it('has no current scope until an assistant resolves one', function () {
    $registry = new AssistantScopeRegistry;
    expect($registry->current())->toBeNull();

    $registry->resolveCurrentUsing(fn () => ['provider' => 'demo', 'ref' => ['uid' => 'u'], 'label' => 'x']);
    expect($registry->current())->toBe(['provider' => 'demo', 'ref' => ['uid' => 'u']]);

    $registry->resolveCurrentUsing(fn () => ['provider' => 'demo']);
    expect($registry->current())->toBeNull();
});
