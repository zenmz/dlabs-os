<?php

namespace App\Widgets\AiChat\Mcp\Tools\Agent;

use App\AgentMesh\Answering\UntrustedText;
use App\AgentMesh\Mesh\PeerCards;
use App\AgentMesh\Models\AgentRoster;
use App\AgentMesh\Registry\AgentRegistry;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;

class AgentListTool extends AgentMeshTool
{
    protected string $name = 'agent_list';

    protected string $description = 'List the agent capabilities on this node and, for every shared project, its members and the capabilities each member offers (from their agent cards). Call first when the owner asks about other people, their work, presence, or free time.';

    public function handle(Request $request): Response
    {
        $cards = app(PeerCards::class);
        $local = [];
        foreach (app(AgentRegistry::class)->cards() as $card) {
            foreach ($card->capabilities as $capability) {
                $local[] = ['id' => $capability->id, 'mode' => $capability->mode, 'model' => $capability->model, 'owner_only' => $capability->ownerOnly,
                    'description' => $capability->description, 'input_schema' => $capability->inputSchema];
            }
        }

        $projects = [];
        $self = self::selfEndpoint();
        foreach (AgentRoster::query()->orderBy('title')->get() as $roster) {
            $members = [];
            foreach ($roster->members as $member) {
                if ($member['endpoint_id'] === $self) {
                    continue;
                }
                $members[] = [
                    'endpoint_id' => $member['endpoint_id'],
                    'name' => UntrustedText::line((string) ($member['display_name'] ?? '')),
                    'capabilities' => $this->capabilities($cards->of($member['endpoint_id'])),
                ];
            }
            $projects[] = ['uid' => UntrustedText::line($roster->uid, 128), 'provider' => UntrustedText::line($roster->provider, 64), 'title' => UntrustedText::line((string) $roster->title), 'members' => $members];
        }

        return $this->json(['local' => $local, 'projects' => $projects]);
    }

    /** @param  array<string, list<array{id: string, mode: string, model: bool}>>  $card */
    private function capabilities(array $card): array
    {
        $out = [];
        foreach ($card as $agent => $capabilities) {
            foreach ($capabilities as $capability) {
                $out[] = ['agent' => $agent] + $capability;
            }
        }

        return $out;
    }
}
