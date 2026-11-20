<?php

namespace App\Plugins\DCalendar\Support;

use App\AgentMesh\Models\AgentRoster;
use App\Services\P2pService;
use Illuminate\Support\Facades\Http;
use Illuminate\Support\Facades\Schema;
use Throwable;

/** Projects an event may be shared to: the core rosters this node is a member of (empty when the mesh is not set up). */
class SharedProjects
{
    public function __construct(private P2pService $p2p) {}

    /** @return list<array{provider:string, uid:string, creator:string, title:string}> */
    public function all(): array
    {
        if (! class_exists(AgentRoster::class) || ! Schema::hasTable('agent_rosters')) {
            return [];
        }
        $self = $this->selfId();
        if ($self === '') {
            return [];
        }

        return AgentRoster::query()->orderBy('title')->get()
            ->filter(fn (AgentRoster $r) => in_array($self, $r->memberIds(), true))
            ->map(fn (AgentRoster $r) => ['provider' => $r->provider, 'uid' => $r->uid, 'creator' => $r->creator, 'title' => (string) $r->title])
            ->values()->all();
    }

    // A short timeout of our own: this runs inside dialog saves, and a hung daemon must not stall them.
    private function selfId(): string
    {
        if (self::$selfId !== null) {
            return self::$selfId;
        }
        try {
            return self::$selfId = (string) (Http::acceptJson()->timeout(2)->get($this->p2p->daemonBase().'/identity')->throw()->json('endpoint_id') ?? '');
        } catch (Throwable) {
            return '';
        }
    }

    private static ?string $selfId = null;

    public function contains(array $ref): bool
    {
        foreach ($this->all() as $p) {
            if ($p['provider'] === ($ref['provider'] ?? null) && $p['uid'] === ($ref['uid'] ?? null) && $p['creator'] === ($ref['creator'] ?? null)) {
                return true;
            }
        }

        return false;
    }
}
