<?php

namespace App\Widgets\AiChat\Mcp\Tools\Agent;

use App\AgentMesh\Answering\UntrustedText;
use App\AgentMesh\Inbound\ResultFields;
use App\AgentMesh\Mesh\PeerCards;
use App\AgentMesh\Models\AgentOutbound;
use App\AgentMesh\Models\AgentRoster;
use App\AgentMesh\Policy\AgentPolicy;
use App\AgentMesh\Policy\Defaults;
use App\AgentMesh\ProjectRef;
use App\AgentMesh\Registry\AgentRegistry;
use App\AgentMesh\Registry\AgentResult;
use App\AgentMesh\Roster\ProjectRoster;
use App\Mcp\Attributes\AllowedWithPeerData;
use App\Services\P2pService;
use App\Widgets\AiChat\Models\AgentConfirmation;
use App\Widgets\AiChat\Services\AgentConfirmations;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;
use Throwable;

/** Shared helpers for the owner's agent-mesh tools; every peer text is returned wrapped as untrusted data. */
#[AllowedWithPeerData]
abstract class AgentMeshTool extends Tool
{
    /** Checked per MCP request, so a long-lived Octane worker follows the flag without re-registering tools. */
    public function shouldRegister(): bool
    {
        return AgentPolicy::enabled();
    }

    protected function json(array $data): Response
    {
        return Response::text((string) json_encode($data, JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES | JSON_PRETTY_PRINT));
    }

    /**
     * Picks one shared project: none given and only one shared, an exact uid, an exact title (case-insensitive), or
     * else a single title containing the text; several candidates are listed back, never guessed.
     *
     * @return array{project: ?ProjectRef, error: ?string}
     */
    protected function project(mixed $uid): array
    {
        $rosters = AgentRoster::query()->get();
        $needle = is_string($uid) ? mb_strtolower(trim($uid)) : '';
        $matches = $needle === '' ? $rosters->all() : self::narrow($rosters->all(), fn ($r) => [$r->uid, (string) $r->title], $needle);
        if (count($matches) === 1) {
            return ['project' => $matches[0]->projectRef(), 'error' => null];
        }

        return ['project' => null, 'error' => $matches === [] ? 'No shared project matches.' : 'Several projects match; name one by uid: '
            .implode(', ', array_map(fn ($r) => UntrustedText::line($r->uid, 64).' ('.UntrustedText::line((string) $r->title).')', array_slice($matches, 0, 10)))];
    }

    /**
     * Resolves a name or endpoint id to one member of the project through the core roster; never guesses. An exact
     * name (case-insensitive) wins over partial ones. The project creator resolves by endpoint id even when the
     * roster does not list them as a member.
     */
    protected function member(ProjectRef $project, string $who): array
    {
        $self = self::selfEndpoint();
        $members = array_values(array_filter(app(ProjectRoster::class)->membersOf($project), fn ($m) => $m['endpoint_id'] !== $self));
        if ($who === $self) {
            return ['endpoint' => null, 'error' => 'That is this node; use agent_invoke for its own capabilities.'];
        }
        if (preg_match('/^[0-9a-f]{64}$/', $who) === 1) {
            return in_array($who, array_column($members, 'endpoint_id'), true) || $who === $project->creator
                ? ['endpoint' => $who, 'error' => null]
                : ['endpoint' => null, 'error' => 'That endpoint is not a member of the project.'];
        }
        $needle = mb_strtolower(trim($who));
        $named = array_values(array_filter($members, fn ($m) => ($m['display_name'] ?? '') !== ''));
        $found = $needle === '' ? [] : self::narrow($named, fn ($m) => [$m['display_name']], $needle);
        if (count($found) === 1) {
            return ['endpoint' => $found[0]['endpoint_id'], 'error' => null];
        }

        return ['endpoint' => null, 'error' => $found === []
            ? 'No member of this project has that name.'
            : 'Several members match; ask the owner which one: '.implode(', ', array_map(fn ($m) => UntrustedText::line($m['display_name']), array_slice($found, 0, 10)))];
    }

    /**
     * @template T
     *
     * @param  list<T>  $items
     * @param  callable(T): list<string>  $fields
     * @return list<T>
     */
    private static function narrow(array $items, callable $fields, string $needle): array
    {
        $exact = array_values(array_filter($items, fn ($i) => in_array($needle, array_map('mb_strtolower', $fields($i)), true)));
        if ($exact !== []) {
            return $exact;
        }

        return array_values(array_filter($items, function ($i) use ($fields, $needle) {
            foreach ($fields($i) as $value) {
                if (mb_stripos($value, $needle) !== false) {
                    return true;
                }
            }

            return false;
        }));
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

    /** A local result counts as peer data when its capability is declared `peerContent` and it carries text or data. */
    protected function carriesPeerContent(string $capability, ?array $result): bool
    {
        if (app(AgentRegistry::class)->capability($capability)?->peerContent !== true) {
            return false;
        }
        $text = ResultFields::text($result);
        $summary = ResultFields::text($result, 'summary');

        return ! in_array($text, ['', ResultFields::NO_TEXT], true) || ! in_array($summary, ['', ResultFields::NO_TEXT], true)
            || ResultFields::data($result) !== null || ResultFields::artifacts($result) !== [];
    }

    protected function proposed(AgentConfirmation $row): array
    {
        return ['status' => 'needs_owner_confirmation', 'confirmation_id' => $row->id, 'capability' => $row->capability,
            'message' => $row->kind === 'action'
                ? 'Shown to the owner in the AI Chat panel; it runs only when they approve. Read the outcome later with agent_results.'
                : 'This chat already contains data from members, so this waits for the owner to approve it in the AI Chat panel exactly as written. Tell the owner; read the outcome later with agent_results. A new chat starts without this restriction.'];
    }

    /** True once this assistant session holds peer-written content; from then on sends toward peers need the owner. */
    protected function tainted(): bool
    {
        return Defaults::taint()->tainted();
    }

    protected function markTainted(): void
    {
        Defaults::taint()->markTainted();
    }

    /** @return array<string, mixed> */
    protected function proposeQuestion(string $kind, ?string $peer, string $capability, ?ProjectRef $project, ?string $question, array $args, ?string $threadId = null): array
    {
        try {
            $row = app(AgentConfirmations::class)->propose($peer, $capability, $project, $args, mb_substr($question ?? $capability, 0, 200), $kind, $question, $threadId);
        } catch (\InvalidArgumentException $e) {
            return ['status' => 'not_sent', 'message' => $e->getMessage()];
        }

        return $this->proposed($row);
    }

    /** @return array<string, mixed> */
    protected function confirmation(AgentConfirmation $row): array
    {
        if ($row->target === 'local' && is_array($row->result['result'] ?? null) && $this->carriesPeerContent($row->capability, $row->result['result'])) {
            $this->markTainted();
        }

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

    protected static function selfEndpoint(): ?string
    {
        try {
            return app(P2pService::class)->endpointId();
        } catch (Throwable) {
            return null;
        }
    }
}
