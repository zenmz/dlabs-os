<?php

namespace App\Listeners;

use App\Events\P2pInboundEvent;
use App\Marketplace\Search\SearchService;
use App\Marketplace\Search\SearchTopic;
use Illuminate\Support\Facades\Log;
use Throwable;

/**
 * Sisi terima pencarian fan-out marketplace (M2) — pola persis
 * `DMarketOrderMailboxListener`: filter `type=mailbox && app=dmarket-search`,
 * dispatch per `msg_type`, dan frame rusak di-log lalu dilanjutkan.
 *
 * Frame yang tak bisa diproses TIDAK boleh melempar keluar: `p2p:listen` memegang
 * satu koneksi SSE untuk seluruh app, jadi satu query jelek dari peer mana pun akan
 * ikut menjatuhkan order, lisensi, dan chat kalau exception lolos.
 */
class ListingSearchMailboxListener
{
    public function __construct(private readonly SearchService $search) {}

    public function handle(P2pInboundEvent $event): void
    {
        $frame = $event->payload;

        if (($frame['type'] ?? null) !== 'mailbox' || ($frame['app'] ?? null) !== SearchTopic::APP) {
            return;
        }

        $decoded = json_decode((string) ($frame['payload'] ?? ''), true);
        if (! is_array($decoded)) {
            return;
        }

        $now = time();

        try {
            match ($frame['msg_type'] ?? null) {
                SearchTopic::MSG_QUERY => $this->search->handleQuery($decoded, $now),
                SearchTopic::MSG_ANSWER => $this->search->handleAnswer($decoded, $now),
                default => null,
            };
        } catch (Throwable $e) {
            Log::warning('ListingSearchMailboxListener: gagal proses frame pencarian', [
                'msg_type' => $frame['msg_type'] ?? null,
                'error' => $e->getMessage(),
            ]);
        }
    }
}
