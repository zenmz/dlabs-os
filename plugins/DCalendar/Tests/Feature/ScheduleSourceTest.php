<?php

use App\AgentMesh\AgentMeshServiceProvider;
use App\Models\WorkspaceTask;
use App\Plugins\DCalendar\Support\CurrentBlock;

beforeEach(function () {
    app()->register(AgentMeshServiceProvider::class);
});

test('core task deadlines reach the calendar through the core.tasks source', function () {
    WorkspaceTask::create(['title' => 'Pay rent', 'status' => 'todo', 'due_date' => '2026-11-24']);
    WorkspaceTask::create(['title' => 'Later', 'status' => 'todo', 'due_date' => '2027-01-10']);

    expect(collect($this->getJson('/api/agent-mesh/schedule/sources')->json('items'))->pluck('id'))->toContain('core.tasks');

    $items = $this->getJson('/api/agent-mesh/schedule/sources/core.tasks?from=2026-11-22T00:00:00Z&to=2026-11-30T00:00:00Z')
        ->assertOk()->assertJsonPath('status', 'ok')->json('items');
    expect($items)->toHaveCount(1)
        ->and($items[0])->toMatchArray(['title' => 'Pay rent', 'all_day' => true, 'due_date' => '2026-11-24', 'open_intent' => ['slug' => 'core.tasks', 'args' => ['task' => WorkspaceTask::first()->id]]]);
});

test('schedule items never become calendar blocks', function () {
    WorkspaceTask::create(['title' => 'Due now', 'status' => 'todo', 'due_date' => now()->toDateString()]);

    expect(app(CurrentBlock::class)->currentBlock())->toBeNull();
});
