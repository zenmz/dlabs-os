<?php

namespace App\Mcp\Tools;

use App\Mcp\Attributes\AllowedWithPeerData;
use App\Services\Workflow\WorkflowStateMachine;
use Illuminate\Contracts\JsonSchema\JsonSchema;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;
use Throwable;

#[AllowedWithPeerData]
class WorkflowCreateTool extends Tool
{
    protected string $name = 'workflow.create';

    protected string $description = 'Creates a new multi-agent workflow with a chained step pipeline (default: architect -> backend -> frontend -> qa).';

    public function schema(JsonSchema $schema): array
    {
        return [
            'title' => $schema->string()->description('Title or name of the project/workflow (required)'),
            'description' => $schema->string()->description('Summary of the workflow goal'),
            'initial_context' => $schema->object()->description('Initial workflow context data (e.g. repo name, issue id, reference documents)'),
        ];
    }

    public function handle(Request $request, WorkflowStateMachine $stateMachine): Response
    {
        $title = trim((string) $request->get('title'));
        if ($title === '') {
            return Response::error('Field "title" is required.');
        }

        try {
            $context = is_array($request->get('initial_context')) ? $request->get('initial_context') : [];
            $workflow = $stateMachine->createWorkflow(
                title: $title,
                description: $request->get('description'),
                steps: [],
                initialContext: $context,
                createdBy: 'AI Agent'
            );

            return Response::json([
                'ok' => true,
                'message' => "Workflow '{$workflow->title}' created.",
                'workflow' => [
                    'id' => $workflow->id,
                    'uuid' => $workflow->uuid,
                    'title' => $workflow->title,
                    'status' => $workflow->status,
                    'current_step' => $workflow->currentStep(),
                    'total_steps' => $workflow->totalSteps(),
                ],
            ]);
        } catch (Throwable $e) {
            return Response::error($e->getMessage());
        }
    }
}
