<?php

namespace App\Widgets\AiChat\Mcp\Tools;

use App\AgentMesh\Answering\UntrustedText;
use App\AgentMesh\Policy\AgentPolicy;
use App\AgentMesh\Policy\Defaults;
use App\Mcp\Attributes\AllowedWithPeerData;
use App\Services\P2pAgentService;
use Illuminate\Contracts\JsonSchema\JsonSchema;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;

/** AI↔AI path (not DChat): blocks until the contact's assistant answers or times out. */
#[AllowedWithPeerData]
class AskPeerAgentTool extends Tool
{
    /** Replaced by the agent-mesh tools while agent_mesh.enabled is on; checked per request. */
    public function shouldRegister(): bool
    {
        return ! AgentPolicy::enabled();
    }

    protected string $name = 'ask_peer_agent';

    protected string $description = 'Ask the AI assistant of ONE other P2P contact (name or endpoint_id) — use when the user asks to check the status of another person/work/info, e.g. "check Rifan\'s work". NOT for regular DChat messages — this is a separate assistant-to-assistant channel, answered from the local context.';

    public function __construct(private P2pAgentService $agent) {}

    public function schema(JsonSchema $schema): array
    {
        return [
            'contact' => $schema->string()
                ->description('Contact name (partial, case-insensitive match) or full endpoint_id.')
                ->required(),
            'question' => $schema->string()
                ->description('Question sent to that contact AI assistant.')
                ->required(),
        ];
    }

    public function handle(Request $request): Response
    {
        $contact = trim((string) $request->get('contact'));
        $question = trim((string) $request->get('question'));
        if ($contact === '' || $question === '') {
            return Response::text('contact and question are required.');
        }

        if (Defaults::taint()->tainted()) {
            return Response::text('This chat already contains data from other people, so it cannot send questions to contacts. Ask the owner to start a new chat for this question.');
        }

        $resolved = $this->agent->resolveContact($contact);
        if ($resolved === null) {
            return Response::text("No contact found matching '{$contact}'.");
        }

        $ask = $this->agent->ask($resolved['endpoint_id'], $question);
        $answer = $this->agent->waitForReply((string) $ask['id'], 25);

        if ($answer === null) {
            $name = $resolved['name'] ?? $resolved['endpoint_id'];

            return Response::text("{$name}'s assistant did not respond (timeout/offline).");
        }

        Defaults::taint()->markTainted();

        return Response::text(UntrustedText::wrap($answer, $resolved['endpoint_id']));
    }
}
