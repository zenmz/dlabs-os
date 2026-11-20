<?php

namespace App\AgentMesh\Tasks;

use App\AgentMesh\Models\AgentTaskInbox;

/**
 * A package that takes tasks of one `kind` from peers. Tasks wait for the owner's review; the handler shows them
 * and calls `TaskInbox::accept()` / `reject()` / `reportStatus()`.
 */
interface TaskKindHandler
{
    /** The package slug sent back as `task.ack.accepted_by_app`. */
    public function slug(): string;

    /** A task landed or was reopened; returns the local id of the handler's own record. */
    public function receive(AgentTaskInbox $task): string;

    /** @param  array{title?: string, description?: ?string, due?: ?string}  $changes */
    public function update(AgentTaskInbox $task, array $changes): void;

    public function unassign(AgentTaskInbox $task, string $reason): void;
}
