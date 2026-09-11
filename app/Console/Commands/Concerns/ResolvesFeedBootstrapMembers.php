<?php

namespace App\Console\Commands\Concerns;

use App\Services\P2pService;

/**
 * Resolusi `members` (endpoint_id bootstrap) utk `P2pService::feedSubscribe()`
 * — dipakai `catalog:catch-up`/`license:catch-up`. WAJIB diisi kalau ini
 * subscribe PERTAMA node ke topic tsb: `ensure_subscribed` daemon (`fabric.rs`)
 * short-circuit permanen begitu topic sudah ada di peta topic in-memory-nya
 * (guard #1/#2) — bootstrap yang dikirim di panggilan BERIKUTNYA tak pernah
 * dipakai lagi selama proses daemon hidup. Subscribe dgn bootstrap KOSONG di
 * panggilan pertama = node jadi "pulau" di topic itu SELAMANYA (sampai
 * daemon di-restart), bukan cuma lambat.
 *
 * Prioritas: `--peer` eksplisit menang mutlak > semua kontak dikenal
 * (`P2pService::listContacts()`) > kosong (fallback, WARNING dicetak — dipakai
 * kalau memang belum ada kontak sama sekali, mis. instalasi baru).
 */
trait ResolvesFeedBootstrapMembers
{
    /**
     * @param  string[]  $explicitPeers  nilai opsi `--peer` (boleh kosong)
     * @return string[]
     */
    protected function resolveFeedBootstrapMembers(P2pService $p2p, array $explicitPeers): array
    {
        if ($explicitPeers !== []) {
            return $explicitPeers;
        }

        $members = array_values(array_filter(array_map(
            fn (array $contact) => $contact['endpoint_id'] ?? null,
            $p2p->listContacts(),
        )));

        if ($members === []) {
            $this->warn('Tak ada kontak dikenal & --peer tak diisi — subscribe topic TANPA bootstrap peer. Kalau ini subscribe PERTAMA node ke topic ini, sync bisa gagal permanen (node jadi "pulau", lihat docblock ResolvesFeedBootstrapMembers). Tambah kontak dulu atau isi --peer=<endpoint_id>.');
        }

        return $members;
    }
}
