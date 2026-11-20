<?php

use App\AgentMesh\AgentMeshServiceProvider;
use App\AgentMesh\Audit\AgentAuditLog;
use App\AgentMesh\Policy\ContactOverrides;
use App\AgentMesh\Policy\PrivateProjects;
use App\AgentMesh\ProjectRef;
use App\AgentMesh\RefusalReason;

const AGENT_MESH_AUDIT_PEER = 'e1000000000000000000000000000000000000000000000000000000000000e1';

beforeEach(fn () => app()->register(AgentMeshServiceProvider::class));

it('records a refused request with its reason and no answer summary', function () {
    $entry = app(AgentAuditLog::class)->record([
        'sender' => AGENT_MESH_AUDIT_PEER,
        'kind' => 'ask',
        'decision' => 'denied',
        'reason' => RefusalReason::Focus,
        'capability' => 'core.presence',
        'corr_id' => 'c-1',
    ]);

    expect($entry->reason)->toBe('focus')
        ->and($entry->summary)->toBeNull();
});

it('writes a redelivered message only once', function () {
    $log = app(AgentAuditLog::class);
    $row = ['sender' => AGENT_MESH_AUDIT_PEER, 'kind' => 'ask', 'decision' => 'answered', 'message_id' => 'dagent:m-1'];
    $log->record($row);
    $log->record($row);

    expect($log->recent())->toHaveCount(1);
});

it('completes an entry with later stages and keeps the policy decision readable', function () {
    $log = app(AgentAuditLog::class);
    $log->record(['sender' => AGENT_MESH_AUDIT_PEER, 'kind' => 'action', 'decision' => 'queued', 'corr_id' => 'c-2']);
    $log->complete(AGENT_MESH_AUDIT_PEER, 'c-2', [
        'owner_decision' => 'approved', 'result' => 'done', 'summary' => 'ok', 'tools' => ['repo.read'], 'cost' => 0.02,
        'decision' => 'tampered',
    ]);

    $entry = $log->recent()->first();
    expect($entry->decision)->toBe('queued')
        ->and($entry->owner_decision)->toBe('approved')
        ->and($entry->result)->toBe('done')
        ->and($entry->tools)->toBe(['repo.read'])
        ->and($entry->cost)->toBe(0.02);
});

it('stores the project_ref fields, not only its hash', function () {
    $project = new ProjectRef('tracker', 'p-9', AGENT_MESH_AUDIT_PEER);
    $entry = app(AgentAuditLog::class)->record([
        'sender' => AGENT_MESH_AUDIT_PEER, 'kind' => 'ask', 'decision' => 'answered', 'project' => $project,
    ]);

    expect($entry->project_key)->toBe($project->key())
        ->and($entry->project_provider)->toBe('tracker')
        ->and($entry->project_uid)->toBe('p-9')
        ->and($entry->project_creator)->toBe(AGENT_MESH_AUDIT_PEER);
});

it('keeps the same message id from two senders apart', function () {
    $log = app(AgentAuditLog::class);
    $log->record(['sender' => AGENT_MESH_AUDIT_PEER, 'kind' => 'ask', 'decision' => 'denied', 'message_id' => 'dagent:x']);
    $log->record(['sender' => str_repeat('f', 64), 'kind' => 'ask', 'decision' => 'denied', 'message_id' => 'dagent:x']);

    expect($log->recent())->toHaveCount(2);
});

it('truncates long input', function () {
    $entry = app(AgentAuditLog::class)->record([
        'sender' => AGENT_MESH_AUDIT_PEER, 'kind' => 'ask', 'decision' => 'answered', 'input' => str_repeat('x', 5000),
    ]);

    expect(mb_strlen($entry->input))->toBe(AgentAuditLog::INPUT_MAX);
});

it('filters recent entries by decision', function () {
    $log = app(AgentAuditLog::class);
    $log->record(['sender' => AGENT_MESH_AUDIT_PEER, 'kind' => 'ask', 'decision' => 'denied']);
    $log->record(['sender' => AGENT_MESH_AUDIT_PEER, 'kind' => 'ask', 'decision' => 'answered']);

    expect($log->recent(['decision' => 'denied']))->toHaveCount(1);
});

it('stores a deny override and clears it', function () {
    $overrides = app(ContactOverrides::class);
    $overrides->deny(AGENT_MESH_AUDIT_PEER);
    expect($overrides->isBlocked(AGENT_MESH_AUDIT_PEER))->toBeTrue();

    $overrides->clear(AGENT_MESH_AUDIT_PEER);
    expect($overrides->isBlocked(AGENT_MESH_AUDIT_PEER))->toBeFalse();
});

it('keeps one private switch per project', function () {
    $project = new ProjectRef('tracker', 'p', AGENT_MESH_AUDIT_PEER);
    $private = app(PrivateProjects::class);
    $private->set($project, true);
    $private->set($project, true);
    expect($private->isPrivate($project))->toBeTrue();

    $private->set($project, false);
    expect($private->isPrivate($project))->toBeFalse();
});
