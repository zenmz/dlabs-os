<?php

namespace App\Plugins\DNode\Support;

use App\Plugins\DNode\Models\PushJob;

/**
 * Hash artefak yang masih diandalkan kiriman yang sedang berjalan. Sumber untuk
 * `PinnedBlobRegistry` — ia mengembalikan id blob saja dan tak perlu tahu apa pun
 * soal P2P.
 *
 * Tawaran yang belum diputuskan SENGAJA tak ikut: byte-nya memang belum ada di blob
 * store mana pun (zip menunggu di disk pengirim), dan memin hash yang belum punya byte
 * membuat tawaran menganggur jadi baris pin abadi yang tak pernah ada yang membersihkan.
 */
final class PushedBlobs
{
    /** @return array<int, string> */
    public static function inFlight(): array
    {
        return PushJob::query()
            ->whereIn('state', [PushJob::STATE_SENT, PushJob::STATE_INSTALLING])
            ->pluck('artifact_sha256')
            ->unique()
            ->values()
            ->all();
    }
}
