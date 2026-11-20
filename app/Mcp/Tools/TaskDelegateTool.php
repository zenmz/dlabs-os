<?php

namespace App\Mcp\Tools;

use App\AgentMesh\Policy\Defaults;
use App\Services\P2pTaskHandoverService;
use Illuminate\Contracts\JsonSchema\JsonSchema;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;
use Throwable;

class TaskDelegateTool extends Tool
{
    protected string $name = 'task.delegate_to_peer';

    protected string $description = 'Delegates a local workspace task to an agent assistant or person on a P2P peer node via the kernel mailbox. Requires the task ID and the peer name or endpoint_id.';

    public function __construct(private P2pTaskHandoverService $handover) {}

    public function schema(JsonSchema $schema): array
    {
        return [
            'id' => $schema->integer()->description('ID of the local workspace task to delegate (required)'),
            'peer' => $schema->string()->description('Peer contact name (partial match) or full 64-hex endpoint_id (required)'),
            'instructions' => $schema->string()->description('Extra instructions for the agent on the target node (optional)'),
        ];
    }

    public function handle(Request $request): Response
    {
        $id = (int) $request->get('id');
        $peer = trim((string) $request->get('peer'));
        $instructions = $request->get('instructions');

        if (! $id || $peer === '') {
            return Response::error('Fields "id" (task) and "peer" are required.');
        }
        if (Defaults::taint()->tainted()) {
            return Response::error('This chat already contains data from other people, so it cannot send tasks to peers. The owner can delegate from the task list, or start a new chat.');
        }

        try {
            $result = $this->handover->delegateTask($id, $peer, $instructions);

            return Response::json([
                'ok' => true,
                'message' => "Task ID #{$id} delegated to peer {$result['recipient_endpoint_id']}.",
                'handover_id' => $result['handover_id'],
                'recipient_endpoint_id' => $result['recipient_endpoint_id'],
            ]);
        } catch (Throwable $e) {
            return Response::error($e->getMessage());
        }
    }
}
