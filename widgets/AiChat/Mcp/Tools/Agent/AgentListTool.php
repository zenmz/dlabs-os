<?php

namespace App\Widgets\AiChat\Mcp\Tools\Agent;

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
                $local[] = ['id' => $capability->id, 'mode' => $capability->mode, 'model' => $capability->model, 'description' => $capability->description];
            }
        }

        $projects = [];
        foreach (AgentRoster::query()->orderBy('title')->get() as $roster) {
            $members = [];
            foreach ($roster->members as $member) {
                $members[] = [
                    'endpoint_id' => $member['endpoint_id'],
                    'name' => $member['display_name'],
                    'capabilities' => $this->capabilities($cards->of($member['endpoint_id'])),
                ];
            }
            $projects[] = ['uid' => $roster->uid, 'provider' => $roster->provider, 'title' => $roster->title, 'members' => $members];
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
