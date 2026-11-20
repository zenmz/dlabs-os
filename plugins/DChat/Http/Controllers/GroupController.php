<?php

namespace App\Plugins\DChat\Http\Controllers;

use App\Plugins\DChat\Models\ChatGroup;
use App\Services\P2pService;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;
use Illuminate\Routing\Controller;
use Throwable;

class GroupController extends Controller
{
    private const HEX64 = 'regex:/^[0-9a-f]{64}$/';

    public function index(P2pService $p2p): JsonResponse
    {
        $owner = $this->owner($p2p);
        if ($owner === null) {
            return $this->daemonDown();
        }

        return response()->json([
            'groups' => ChatGroup::query()->where('owner_endpoint_id', $owner)->orderBy('id')->get()
                ->map(fn (ChatGroup $g) => $g->toClient())->all(),
        ]);
    }

    // Keys are merged, never replaced: a lost key leaves that epoch's messages unreadable.
    public function upsert(Request $request, P2pService $p2p, string $topic): JsonResponse
    {
        $owner = $this->owner($p2p);
        if ($owner === null) {
            return $this->daemonDown();
        }

        $data = $request->validate([
            'id' => ['required', 'string', 'max:64'],
            'title' => ['required', 'string', 'max:120'],
            'members' => ['present', 'array', 'max:256'],
            'members.*' => ['string', self::HEX64],
            'admins' => ['nullable', 'array', 'max:256'],
            'admins.*' => ['string', self::HEX64],
            'avatar' => ['nullable', 'string', 'max:65536', 'regex:/^data:image\/(jpeg|png|webp);base64,[A-Za-z0-9+\/=]+$/'],
            'keyRotatedAt' => ['nullable', 'integer', 'min:0'],
            'keys' => ['present', 'array', 'max:'.ChatGroup::MAX_KEYS],
            'keys.*.hex' => ['required', 'string', self::HEX64],
            'keys.*.epoch' => ['required', 'integer', 'min:0'],
            'createdAt' => ['nullable', 'integer', 'min:0'],
            'updatedAt' => ['nullable', 'integer', 'min:0'],
        ]);

        $group = ChatGroup::query()->firstOrNew(['owner_endpoint_id' => $owner, 'topic' => $topic]);
        $incomingMs = (int) ($data['updatedAt'] ?? 0);
        $newer = ! $group->exists || $incomingMs >= $group->updated_ms;

        $group->keys = ChatGroup::mergeKeys($data['keys'], $group->keys ?? []);
        $group->key_rotated_ms = max((int) ($data['keyRotatedAt'] ?? 0), (int) $group->key_rotated_ms);
        if ($newer) {
            $group->gid = $data['id'];
            $group->title = $data['title'];
            $group->members = array_values(array_unique(array_diff($data['members'], [$owner])));
            $group->admins = array_values(array_unique($data['admins'] ?? []));
            $group->avatar = $data['avatar'] ?? null;
            $group->updated_ms = $incomingMs;
        }
        if (! $group->created_ms) {
            $group->created_ms = (int) ($data['createdAt'] ?? 0);
        }
        $group->save();

        return response()->json(['group' => $group->toClient()]);
    }

    public function destroy(P2pService $p2p, string $topic): JsonResponse
    {
        $owner = $this->owner($p2p);
        if ($owner === null) {
            return $this->daemonDown();
        }

        ChatGroup::query()->where('owner_endpoint_id', $owner)->where('topic', $topic)->delete();

        return response()->json(['ok' => true]);
    }

    /** Groups belong to the daemon identity, so without the daemon there is no owner to file them under. */
    private function owner(P2pService $p2p): ?string
    {
        try {
            $id = $p2p->endpointId();
        } catch (Throwable) {
            return null;
        }

        return preg_match('/^[0-9a-f]{64}$/', $id) ? $id : null;
    }

    private function daemonDown(): JsonResponse
    {
        return response()->json([
            'message' => __('dchat::errors.daemon_unreachable'),
            'key' => 'dchat::errors.daemon_unreachable',
            'params' => [],
        ], 503);
    }
}
