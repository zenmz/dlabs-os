<?php

use App\Support\AssistantScopeRegistry;
use Tests\TestCase;

uses(TestCase::class);

it('returns the block of a registered provider', function () {
    $registry = new AssistantScopeRegistry;
    $registry->register('demo', fn (array $ref) => $ref['id'] === 1 ? 'Project one' : null);

    expect($registry->has('demo'))->toBeTrue()
        ->and($registry->context('demo', ['id' => 1]))->toBe('Project one')
        ->and($registry->context('demo', ['id' => 2]))->toBeNull();
});

it('hands the focus to the provider', function () {
    $registry = new AssistantScopeRegistry;
    $registry->register('demo', fn (array $ref, array $focus) => 'task '.($focus['task'] ?? '-'));

    expect($registry->context('demo', ['id' => 1], ['task' => 7]))->toBe('task 7')
        ->and($registry->context('demo', ['id' => 1]))->toBe('task -');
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

    expect($registry->context('boom', []))->toBeNull()
        ->and($registry->context('blank', []))->toBeNull();
});
