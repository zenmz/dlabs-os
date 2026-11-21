<?php

namespace App\Mcp\Tools;

use App\Mcp\Attributes\AllowedWithPeerData;
use App\Models\WorkspaceTask;
use Illuminate\Contracts\JsonSchema\JsonSchema;
use Illuminate\Support\Carbon;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;

#[AllowedWithPeerData]
class TaskCreateTool extends Tool
{
    protected string $name = 'task.create';

    protected string $description = 'Creates a new task/action item in the workspace to-do list. Requires title; description, priority, due_date and tags are optional.';

    public function schema(JsonSchema $schema): array
    {
        return [
            'title' => $schema->string()->description('Short task title (required)'),
            'description' => $schema->string()->description('Description or breakdown of the work steps'),
            'priority' => $schema->string()->description('Priority level: low, medium, high, urgent (default: medium)'),
            'due_date' => $schema->string()->description('Due date in YYYY-MM-DD format'),
            'tags' => $schema->array()->description('Array of tags or categories (e.g. ["backend", "docs"])'),
        ];
    }

    public function handle(Request $request): Response
    {
        $title = trim((string) $request->get('title'));
        if ($title === '') {
            return Response::error('Field "title" is required.');
        }

        $priority = in_array($request->get('priority'), ['low', 'medium', 'high', 'urgent'], true)
            ? $request->get('priority')
            : 'medium';

        $dueDate = null;
        if ($request->get('due_date')) {
            try {
                $dueDate = Carbon::parse($request->get('due_date'))->toDateString();
            } catch (\Throwable) {
                // invalid date stays null
            }
        }

        $task = WorkspaceTask::create([
            'title' => $title,
            'description' => $request->get('description'),
            'status' => 'todo',
            'priority' => $priority,
            'due_date' => $dueDate,
            'tags' => is_array($request->get('tags')) ? array_values($request->get('tags')) : null,
            'metadata' => ['created_via' => 'mcp_agent'],
        ]);

        return Response::json([
            'ok' => true,
            'message' => "Task \"{$task->title}\" created (ID: {$task->id}).",
            'task' => $task,
        ]);
    }
}
