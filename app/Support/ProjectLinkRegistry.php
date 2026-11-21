<?php

namespace App\Support;

use App\AgentMesh\Answering\UntrustedText;
use App\AgentMesh\Policy\AgentPolicy;
use App\AgentMesh\Registry\AgentRegistry;
use App\AgentMesh\Registry\Capability;
use Throwable;

/**
 * The owner's projects across packages on this node, linked by the real path of their repo (40-agent-mesh.md §3.10).
 * A package registers `provider => fn(): iterable<{uid, title, repo, args}>`; `provider` is also its agent id on the card, and `args`
 * is what that agent's capabilities take for the project (trusted from the package). Links never authorize a peer. A singleton.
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
                return $entry['real'];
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
        $repo = null;
        foreach ($this->entries($provider) as $entry) {
            if ($entry['uid'] === $uid) {
                $repo = $entry['repo'];
            }
        }
        if ($repo === null) {
            return [];
        }
        $out = [];
        foreach (array_keys($this->providers) as $other) {
            if ($other === $provider) {
                continue;
            }
            foreach ($this->entries($other) as $entry) {
                // a link without args cannot be called, so it is not offered
                if ($entry['repo'] === $repo && $entry['args'] !== []) {
                    $out[] = ['provider' => $other, 'uid' => $entry['uid'], 'title' => $entry['title'], 'args' => $entry['args'], 'capabilities' => self::capabilitiesOf($other)];
                }
            }
        }

        return $out;
    }

    /** Lines for an assistant scope block naming each linked project and the exact `agent_invoke` call; null when there is none. */
    public function describe(string $provider, string $uid): ?string
    {
        // the links point at agent_invoke, which exists only while the mesh is on
        if (class_exists(AgentPolicy::class) && ! AgentPolicy::enabled()) {
            return null;
        }
        $linked = $this->linkedTo($provider, $uid);
        if ($linked === []) {
            return null;
        }
        $lines = ['Linked projects on this node (same repository), reachable with agent_invoke; every action waits for the owner to confirm:'];
        foreach ($linked as $link) {
            $caps = array_map(fn (array $c) => $c['id'].' ('.$c['mode'].($c['owner_only'] ? ', owner-only' : '').')', $link['capabilities']);
            // the title is JSON-encoded so a quote in a peer-written name cannot fake an args field on this line
            $lines[] = '- '.$link['provider'].' '.json_encode(UntrustedText::line($link['title'], 80), JSON_UNESCAPED_UNICODE).': args '.json_encode($link['args'], JSON_UNESCAPED_SLASHES)
                .($caps === [] ? '' : '; capabilities: '.implode(', ', $caps));
        }

        return implode("\n", $lines);
    }

    /** @return list<array{uid: string, title: string, repo: ?string, real: ?string, args: array}> */
    private function entries(string $provider): array
    {
        $list = $this->providers[$provider] ?? null;
        if ($list === null) {
            return [];
        }
        try {
            $out = [];
            foreach ($list() as $entry) {
                if (! is_array($entry) || ! is_string($entry['uid'] ?? null) || (isset($entry['title']) && ! is_string($entry['title']))) {
                    continue;
                }
                $repo = is_string($entry['repo'] ?? null) && $entry['repo'] !== '' ? realpath($entry['repo']) : false;
                $out[] = [
                    'uid' => $entry['uid'],
                    'title' => (string) ($entry['title'] ?? ''),
                    'repo' => $repo === false ? null : self::pathKey($repo),
                    'real' => $repo === false ? null : $repo,
                    'args' => is_array($entry['args'] ?? null) ? $entry['args'] : [],
                ];
            }

            return $out;
        } catch (Throwable $e) {
            report($e);

            return [];
        }
    }

    /** macOS and Windows file systems ignore case by default, and realpath() keeps the caller's spelling on macOS. */
    private static function pathKey(string $real): string
    {
        return in_array(PHP_OS_FAMILY, ['Darwin', 'Windows'], true) ? mb_strtolower($real) : $real;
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
