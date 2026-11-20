<?php

namespace App\Widgets\AiChat\Mcp\Tools\Agent;

use App\AgentMesh\Inbound\ResultFields;
use App\AgentMesh\Registry\AgentRegistry;
use App\AgentMesh\Registry\Caller;
use App\Widgets\AiChat\Services\AgentConfirmations;
use Illuminate\Contracts\JsonSchema\JsonSchema;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;

class AgentInvokeTool extends AgentMeshTool
{
    protected string $name = 'agent_invoke';

    protected string $description = 'Run a capability of an agent on THIS node for the owner. A "read" capability runs at once. An "action" capability (changes something or starts work in another package) is only proposed: it returns needs_owner_confirmation and runs when the owner approves it in the AI Chat panel; tell the owner what you proposed. "pending" results finish later; read them with agent_results.';

    public function schema(JsonSchema $schema): array
    {
        return [
            'capability' => $schema->string()->description('Capability id, e.g. "tracker.member_activity".')->required(),
            'args' => $schema->object()->description('Arguments per the capability input schema.'),
            'summary' => $schema->string()->description('For actions: one sentence the owner sees on the confirmation card.'),
        ];
    }

    public function handle(Request $request): Response
    {
        $registry = app(AgentRegistry::class);
        $id = (string) $request->get('capability');
        $capability = $registry->capability($id);
        if ($capability === null) {
            return $this->json(['status' => 'unavailable', 'capability' => $id, 'message' => 'This capability is not available on this node.']);
        }
        $args = is_array($request->get('args')) ? $request->get('args') : [];
        if ($capability->mode === 'action') {
            try {
                $row = app(AgentConfirmations::class)->propose(null, $id, null, $args, (string) $request->get('summary'));
            } catch (\InvalidArgumentException $e) {
                return $this->json(['status' => 'not_sent', 'message' => $e->getMessage()]);
            }

            return $this->json($this->proposed($row));
        }

        if ($args !== [] && $this->tainted()) {
            return $this->json($this->proposeQuestion('read_question', null, $id, null, (string) json_encode($args), $args));
        }

        $result = $registry->invoke($id, $args, Caller::owner());
        $text = ResultFields::text($result->result);
        if ($capability->peerContent && (! in_array($text, ['', ResultFields::NO_TEXT], true) || ResultFields::data($result->result) !== null)) {
            $this->markTainted();
        }

        return $this->json($this->result($result) + ['capability' => $id]);
    }
}
