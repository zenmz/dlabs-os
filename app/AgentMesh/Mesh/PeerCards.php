<?php

namespace App\AgentMesh\Mesh;

use App\AgentMesh\Registry\Capability;
use Illuminate\Support\Facades\DB;

/** Cards peers announced to this node; display and selection only, never authorization. */
class PeerCards
{
    public const MAX_CAPABILITIES = 64;

    public const MAX_AGENTS_PER_PEER = 32;

    /**
     * @return 'stored'|'malformed'|'over_limit'
     */
    public function store(string $endpointId, mixed $payload): string
    {
        $agent = is_array($payload) ? ($payload['agent'] ?? null) : null;
        $capabilities = is_array($payload) ? ($payload['capabilities'] ?? null) : null;
        if (! is_string($agent) || ! preg_match('/^[a-z0-9][a-z0-9_-]{0,63}$/', $agent)
            || ! is_array($capabilities) || ! array_is_list($capabilities) || count($capabilities) > self::MAX_CAPABILITIES) {
            return 'malformed';
        }

        $clean = [];
        foreach ($capabilities as $capability) {
            $id = is_array($capability) ? ($capability['id'] ?? null) : null;
            $mode = is_array($capability) ? ($capability['mode'] ?? null) : null;
            $model = is_array($capability) ? ($capability['model'] ?? null) : null;
            $async = is_array($capability) ? ($capability['async_max_minutes'] ?? null) : null;
            if (! is_string($id) || ! str_starts_with($id, $agent.'.') || strlen($id) > 128
                || ! preg_match('/^[a-z0-9][a-z0-9_-]*\.[a-z0-9_]+$/', $id)
                || ! in_array($mode, Capability::MODES, true) || ! is_bool($model)) {
                return 'malformed';
            }
            // an out-of-range limit drops only that capability, so one bad entry does not hide the peer's others
            if ($async !== null && (! is_int($async) || $async < 1 || $async > Capability::ASYNC_MAX_MINUTES)) {
                continue;
            }
            $clean[$id] = ['id' => $id, 'mode' => $mode, 'model' => $model] + ($mode === 'action' && $async !== null ? ['async_max_minutes' => $async] : []);
        }

        if ($clean === []) {
            DB::table('agent_peer_cards')->where(['endpoint_id' => $endpointId, 'agent' => $agent])->delete();

            return 'stored';
        }

        $exists = DB::table('agent_peer_cards')->where(['endpoint_id' => $endpointId, 'agent' => $agent])->exists();
        if (! $exists && DB::table('agent_peer_cards')->where('endpoint_id', $endpointId)->count() >= self::MAX_AGENTS_PER_PEER) {
            return 'over_limit';
        }

        DB::table('agent_peer_cards')->updateOrInsert(
            ['endpoint_id' => $endpointId, 'agent' => $agent],
            ['capabilities' => json_encode(array_values($clean)), 'created_at' => now(), 'updated_at' => now()],
        );

        return 'stored';
    }

    /** @return array{id: string, mode: string, model: bool, async_max_minutes?: int}|null */
    public function find(string $endpointId, string $capabilityId): ?array
    {
        $agent = explode('.', $capabilityId, 2)[0];
        $row = DB::table('agent_peer_cards')->where(['endpoint_id' => $endpointId, 'agent' => $agent])->first();
        foreach (json_decode((string) ($row->capabilities ?? '[]'), true) ?: [] as $capability) {
            if (($capability['id'] ?? null) === $capabilityId) {
                return $capability;
            }
        }

        return null;
    }

    /** @return array<string, list<array{id: string, mode: string, model: bool}>> */
    public function of(string $endpointId): array
    {
        return DB::table('agent_peer_cards')->where('endpoint_id', $endpointId)->orderBy('agent')->get()
            ->mapWithKeys(fn ($row) => [$row->agent => json_decode($row->capabilities, true)])
            ->all();
    }

    public function forget(string $endpointId): void
    {
        DB::table('agent_peer_cards')->where('endpoint_id', $endpointId)->delete();
    }
}
