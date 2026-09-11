<?php

namespace App\Marketplace\Store;

use App\Licensing\DomainSeparation;
use App\Marketplace\Listing\ListingTopic;
use App\Marketplace\Store\Models\FollowedMerchant;
use App\Services\P2pService;

/**
 * Penjual yang diikuti node ini — sekaligus **gerbang** apa yang boleh masuk store
 * (52-marketplace/00-listing-and-seller.md §"Kendali spam ada di sisi PENERIMA").
 *
 * Mengikuti = berlangganan feed penjual itu. Berhenti mengikuti = berhenti
 * berlangganan; listing yang sudah tersimpan boleh dibuang sebagai cache lokal —
 * itu BUKAN delete domain, objeknya tetap hidup di penerbitnya.
 */
final class MerchantSubscriptions
{
    public function __construct(private readonly P2pService $p2p) {}

    /** @return string[] endpoint_id penjual yang diikuti */
    public function following(): array
    {
        return FollowedMerchant::query()->pluck('endpoint_id')->all();
    }

    public function isFollowing(string $endpointId): bool
    {
        return FollowedMerchant::query()->whereKey($endpointId)->exists();
    }

    public function follow(string $endpointId, ?string $note, int $now): void
    {
        // Subscribe DULU, catat kemudian: kalau daemon menolak, jangan sampai node
        // ini mengira dirinya berlangganan sesuatu yang tak pernah tersambung.
        $this->p2p->feedSubscribe($this->feedIdFor($endpointId), [$endpointId]);

        FollowedMerchant::query()->updateOrCreate(
            ['endpoint_id' => $endpointId],
            ['note' => $note, 'followed_at' => $now],
        );
    }

    public function unfollow(string $endpointId): void
    {
        FollowedMerchant::query()->whereKey($endpointId)->delete();
    }

    /** Feed penjual yang diikuti → dipakai listener untuk mencocokkan `feed_id` frame masuk. */
    public function followedFeedIds(): array
    {
        $map = [];
        foreach ($this->following() as $endpointId) {
            $map[$this->feedIdFor($endpointId)] = $endpointId;
        }

        return $map;
    }

    /** Pastikan seluruh langganan aktif di daemon — dipanggil setelah daemon restart. */
    public function resubscribeAll(): int
    {
        $count = 0;
        foreach ($this->following() as $endpointId) {
            $this->p2p->feedSubscribe($this->feedIdFor($endpointId), [$endpointId]);
            $count++;
        }

        return $count;
    }

    public function feedIdFor(string $endpointId): string
    {
        return ListingTopic::feedId(DomainSeparation::NETWORK_ID, $endpointId);
    }
}
