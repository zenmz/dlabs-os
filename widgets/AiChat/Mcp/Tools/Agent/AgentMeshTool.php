<?php

namespace App\Widgets\AiChat\Mcp\Tools\Agent;

use App\AgentMesh\Answering\UntrustedText;
use App\AgentMesh\Mesh\PeerCards;
use App\AgentMesh\Models\AgentOutbound;
use App\AgentMesh\Models\AgentRoster;
use App\AgentMesh\ProjectRef;
use App\AgentMesh\Registry\AgentResult;
use App\AgentMesh\Roster\ProjectRoster;
use App\Widgets\AiChat\Models\AgentConfirmation;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;

/** Shared helpers for the owner's agent-mesh tools; every peer text is returned wrapped as untrusted data. */
abstract class AgentMeshTool extends Tool
{
    protected function json(array $data): Response
    {
        return Response::text((string) json_encode($data, JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES | JSON_PRETTY_PRINT));
    }

    /** @return array{project: ?ProjectRef, error: ?string} */
    protected function project(mixed $uid): array
    {
        $matches = [];
        foreach (AgentRoster::query()->get() as $roster) {
            if (! is_string($uid) || $uid === '' || $roster->uid === $uid || mb_stripos($roster->title, $uid) !== false) {
                $matches[] = $roster->projectRef();
            }
        }
        if (count($matches) === 1) {
            return ['project' => $matches[0], 'error' => null];
        }

        return ['project' => null, 'error' => $matches === [] ? 'No shared project matches.' : 'Several projects match; name one: '
            .implode(', ', array_map(fn (ProjectRef $p) => $p->uid, $matches))];
    }

    /** Resolves a name or endpoint id to one member of the project through the core roster; never guesses. */
    protected function member(ProjectRef $project, string $who): array
    {
        $members = app(ProjectRoster::class)->membersOf($project);
        if (preg_match('/^[0-9a-f]{64}$/', $who) === 1) {
            return in_array($who, array_column($members, 'endpoint_id'), true) || $who === $project->creator
                ? ['endpoint' => $who, 'error' => null]
                : ['endpoint' => null, 'error' => 'That endpoint is not a member of the project.'];
        }
        $found = array_values(array_filter($members, fn ($m) => $m['display_name'] !== '' && mb_stripos($m['display_name'], $who) !== false));
        if (count($found) === 1) {
            return ['endpoint' => $found[0]['endpoint_id'], 'error' => null];
        }

        return ['endpoint' => null, 'error' => $found === []
            ? "No member of this project is called {$who}."
            : 'Several members match; ask the owner which one: '.implode(', ', array_column($found, 'display_name'))];
    }

    protected function offers(string $peer, string $capability, string $mode): bool
    {
        foreach (app(PeerCards::class)->of($peer) as $capabilities) {
            foreach ($capabilities as $c) {
                if (($c['id'] ?? null) === $capability && ($c['mode'] ?? null) === $mode) {
                    return true;
                }
            }
        }

        return false;
    }

    protected function proposed(AgentConfirmation $row): array
    {
        return ['status' => 'needs_owner_confirmation', 'confirmation_id' => $row->id, 'capability' => $row->capability,
            'message' => 'Shown to the owner in the AI Chat panel; it runs only when they approve. Read the outcome later with agent_results.'];
    }

    /** @return array<string, mixed> */
    protected function confirmation(AgentConfirmation $row): array
    {
        $outbound = $row->corr_id !== null && $row->target === 'peer' ? AgentOutbound::query()->where('corr_id', $row->corr_id)->first() : null;

        return array_filter([
            'confirmation_id' => $row->id,
            'capability' => $row->capability,
            'peer' => $row->peer,
            'owner_decision' => $row->status,
            'request' => $outbound !== null ? $this->outbound($outbound) : null,
            'result' => $outbound === null && is_array($row->result) ? ['status' => $row->result['status'] ?? null]
                + (is_array($row->result['result'] ?? null) ? ['result' => $this->wrapResult($row->result['result'], 'local')] : []) : null,
        ], fn ($v) => $v !== null);
    }

    protected function result(AgentResult $result): array
    {
        return array_filter([
            'status' => $result->status,
            'corr_id' => $result->corrId,
            'reason' => $result->reason?->value,
            'result' => $result->result === null ? null : $this->wrapResult($result->result, 'local'),
        ], fn ($v) => $v !== null);
    }

    /** @return array<string, mixed> */
    protected function outbound(AgentOutbound $row): array
    {
        return array_filter([
            'corr_id' => $row->corr_id,
            'peer' => $row->recipient,
            'capability' => $row->capability,
            'thread_id' => $row->thread_id,
            'status' => $row->status,
            'sent_at' => $row->created_at?->toIso8601String(),
            'reason' => $row->reason,
            'answer' => $row->result === null ? null : $this->wrapResult($row->result, $row->recipient),
        ], fn ($v) => $v !== null);
    }

    /** @param  array<string, mixed>  $result */
    protected function wrapResult(array $result, string $from): array
    {
        $out = [];
        foreach (['text', 'summary'] as $key) {
            if (is_string($result[$key] ?? null) && $result[$key] !== '') {
                $out[$key] = UntrustedText::wrap($result[$key], $from);
            }
        }
        if (is_array($result['data'] ?? null)) {
            $out['data'] = UntrustedText::wrap((string) json_encode($result['data'], JSON_UNESCAPED_UNICODE), $from);
        }
        if (is_array($result['artifacts'] ?? null) && $result['artifacts'] !== []) {
            $out['artifacts'] = UntrustedText::wrap((string) json_encode($result['artifacts'], JSON_UNESCAPED_UNICODE), $from);
        }

        return $out;
    }
}
