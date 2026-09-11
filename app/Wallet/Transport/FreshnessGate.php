<?php

namespace App\Wallet\Transport;

use App\Wallet\Store\Models\FeedCursorRecord;

/**
 * Seberapa baru pengetahuan node ini tentang sebuah feed.
 *
 * Yang dicatat adalah **kapan node terakhir mendengar sesuatu**, bukan
 * `created_at` block terakhir. Dua pertanyaan itu terlihat mirip dan
 * jawabannya berbeda: pool yang memang sepi sepanjang akhir pekan tetap
 * "tersambung" (dan saldonya boleh dipercaya), sementara node yang terputus
 * dari mesh tidak — walau block terakhir yang dipegangnya baru berumur satu
 * menit saat sambungannya putus.
 *
 * Kegagalan mode-nya sengaja fail-closed: feed yang belum pernah terdengar
 * sama sekali dianggap stale, bukan segar. Node yang baru dipasang tahu
 * paling sedikit dari siapa pun, dan itu justru saat paling berbahaya untuk
 * membelanjakan apa pun.
 */
final class FreshnessGate
{
    public function __construct(private readonly int $windowSeconds) {}

    /** Catat bahwa sesuatu terdengar di feed ini. */
    public function record(string $feedId, int $now): void
    {
        $row = FeedCursorRecord::query()->whereKey($feedId)->first();

        FeedCursorRecord::query()->updateOrCreate(
            ['feed_id' => $feedId],
            [
                'last_event_at' => $now,
                'events_seen' => ($row?->events_seen ?? 0) + 1,
                'last_checked_at' => $now,
            ],
        );
    }

    public function lastHeardAt(string $feedId): ?int
    {
        return FeedCursorRecord::query()->whereKey($feedId)->first()?->last_event_at;
    }

    public function isStale(string $feedId, int $now): bool
    {
        $last = $this->lastHeardAt($feedId);

        return $last === null || ($now - $last) > $this->windowSeconds;
    }

    public function windowSeconds(): int
    {
        return $this->windowSeconds;
    }
}
