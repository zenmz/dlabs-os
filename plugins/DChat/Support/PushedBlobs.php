<?php

namespace App\Plugins\DChat\Support;

use App\Plugins\DChat\Models\PackageJob;

/**
 * Artifact hashes still relied on by in-flight transfers; source for `PinnedBlobRegistry`.
 * Undecided offers are deliberately excluded: their bytes are not in any blob store yet, and pinning them would create permanent pin rows.
 */
final class PushedBlobs
{
    /** @return array<int, string> */
    public static function inFlight(): array
    {
        return PackageJob::query()
            ->whereIn('state', [PackageJob::STATE_SENT, PackageJob::STATE_INSTALLING])
            ->pluck('artifact_sha256')
            ->unique()
            ->values()
            ->all();
    }
}
