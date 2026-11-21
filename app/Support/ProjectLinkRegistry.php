<?php

namespace App\Support;

use App\AgentMesh\Answering\UntrustedText;
use App\AgentMesh\Registry\AgentRegistry;
use App\AgentMesh\Registry\Capability;
use Throwable;

/**
 * The owner's projects across packages on this node, linked by the real path of their repo (40-agent-mesh.md §3.10).
 * A package registers `provider => fn(): iterable<{uid, title, repo, args}>`, where `args` is what its agent's capabilities
 * take for that project. Links never authorize a peer. A singleton.
 */
class ProjectLinkRegistry
{
    /** @var array<string, callable(): iterable<array{uid: string, title: string, repo: ?string, args: array}>> */
    private array $providers = [];

    public function register(string $provider, callable $projects): void
    {
        $this->providers[$provider] = $projects;
    }

    /** Real repo path of one project, or null when it has none or the provider is absent. */
    public function repoOf(string $provider, string $uid): ?string
    {
        foreach ($this->entries($provider) as $entry) {
            if ($entry['uid'] === $uid) {
                return $entry['repo'];
            }
        }

        return null;
    }

    /**
     * Projects of other packages on the same repo, each with its capabilities and the args to call them with.
     *
     * @return list<array{provider: string, uid: string, title: string, args: array, capabilities: list<array{id: string, mode: string, owner_only: bool, description: string}>}>
     */
    public function linkedTo(string $provider, string $uid): array
    {
        $repo = $this->repoOf($provider, $uid);
        if ($repo === null) {
            return [];
        }
        $out = [];
        foreach (array_keys($this->providers) as $other) {
            if ($other === $provider) {
                continue;
            }
            foreach ($this->entries($other) as $entry) {
                if ($entry['repo'] === $repo) {
                    $out[] = ['provider' => $other, 'uid' => $entry['uid'], 'title' => $entry['title'], 'args' => $entry['args'], 'capabilities' => self::capabilitiesOf($other)];
                }
            }
        }

        return $out;
    }

    /** Lines for an assistant scope block naming each linked project and the exact `agent_invoke` call; null when there is none. */
    public function describe(string $provider, string $uid): ?string
    {
        $linked = $this->linkedTo($provider, $uid);
        if ($linked === []) {
            return null;
        }
        $lines = ['Linked projects on this node (same repository), reachable with agent_invoke; actions marked owner-only always wait for the owner to confirm:'];
        foreach ($linked as $link) {
            $caps = array_map(fn (array $c) => $c['id'].' ('.$c['mode'].($c['owner_only'] ? ', owner-only' : '').')', $link['capabilities']);
            $lines[] = '- '.$link['provider'].' "'.UntrustedText::line($link['title'], 80).'": args '.json_encode($link['args'], JSON_UNESCAPED_SLASHES)
                .($caps === [] ? '' : '; capabilities: '.implode(', ', $caps));
        }

        return implode("\n", $lines);
    }

    /** @return list<array{uid: string, title: string, repo: ?string, args: array}> */
    private function entries(string $provider): array
    {
        $list = $this->providers[$provider] ?? null;
        if ($list === null) {
            return [];
        }
        try {
            $out = [];
            foreach ($list() as $entry) {
                if (! is_array($entry) || ! is_string($entry['uid'] ?? null)) {
                    continue;
                }
                $repo = is_string($entry['repo'] ?? null) && $entry['repo'] !== '' ? realpath($entry['repo']) : false;
                $out[] = [
                    'uid' => $entry['uid'],
                    'title' => (string) ($entry['title'] ?? ''),
                    'repo' => $repo === false ? null : $repo,
                    'args' => is_array($entry['args'] ?? null) ? $entry['args'] : [],
                ];
            }

            return $out;
        } catch (Throwable $e) {
            report($e);

            return [];
        }
    }

    /** @return list<array{id: string, mode: string, owner_only: bool, description: string}> */
    private static function capabilitiesOf(string $provider): array
    {
        if (! app()->bound(AgentRegistry::class)) {
            return [];
        }
        $card = app(AgentRegistry::class)->cards()[$provider] ?? null;

        return $card === null ? [] : array_map(fn (Capability $c) => [
            'id' => $c->id, 'mode' => $c->mode, 'owner_only' => $c->ownerOnly, 'description' => $c->description,
        ], $card->capabilities);
    }
}
