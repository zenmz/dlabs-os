<?php

namespace App\Listeners;

use App\Events\P2pInboundEvent;
use App\Wallet\Transport\WalletTopic;
use App\Wallet\WalletNode;
use Illuminate\Support\Facades\Log;
use Throwable;

/**
 * Sisi terima DWallet: tangkap SSE `type=feed` dari jembatan `p2p:listen` (yang
 * sama dipakai licensing/katalog), saring topic pool ini, jalankan lewat
 * pipeline yang SAMA dengan catch-up.
 *
 * Satu pipeline untuk dua pemicu, bukan dua jalur: kalau live dan catch-up
 * punya kode masing-masing, salah satunya akan menerima sesuatu yang ditolak
 * yang lain — dan node yang menerima lewat jalur berbeda akan punya state yang
 * berbeda pula, yang justru kelas cacat paling mahal di ledger kepemilikan.
 */
class WalletFeedIngestListener
{
    public function __construct(private readonly WalletNode $node) {}

    public function handle(P2pInboundEvent $event): void
    {
        $frame = $event->payload;

        if (($frame['type'] ?? null) !== 'feed') {
            return;
        }

        if (($frame['app'] ?? null) !== WalletTopic::APP) {
            return;
        }

        $feedId = (string) ($frame['feed_id'] ?? '');

        if ($feedId !== $this->node->ledgerFeedId() && $feedId !== $this->node->directoryFeedId()) {
            return;
        }

        $raw = base64_decode((string) ($frame['payload'] ?? ''), true);
        $envelope = $raw === false ? null : json_decode($raw, true);

        if (! is_array($envelope)) {
            return;
        }

        $now = time();

        // Cursor dicatat SEBELUM ingest dan tanpa peduli hasilnya: yang
        // dijawabnya adalah "apakah aku masih tersambung", dan event yang
        // ditolak pun membuktikan sambungannya hidup. Mencatatnya hanya saat
        // ingest berhasil akan membuat node menyatakan dirinya stale justru saat
        // ia sedang sibuk menolak block palsu.
        $this->node->freshness()->record($feedId, $now);

        try {
            if ($feedId === $this->node->ledgerFeedId()) {
                $pipeline = $this->node->ledgerPipeline();
                $result = $pipeline->ingest($envelope, $now);
                $pipeline->reprocessQuarantine($now);
            } else {
                $pipeline = $this->node->directoryPipeline();
                $result = $pipeline->ingest($envelope, $now);
                $pipeline->reprocessQuarantine($now);
            }
        } catch (Throwable $e) {
            Log::warning('dwallet: ingest feed gagal', ['feed_id' => $feedId, 'error' => $e->getMessage()]);

            return;
        }

        // Ditulis ke log walau "cuma" duplicate/quarantined: di jaringan, yang
        // paling mahal untuk didiagnosis belakangan adalah event yang tidak
        // meninggalkan jejak sama sekali.
        Log::info('dwallet: ingest feed', [
            'feed_id' => $feedId,
            'outcome' => $result->outcome->value,
            'event_hash' => $result->eventHash,
            'reason' => $result->reason,
            'rules' => $result->rules,
        ]);
    }
}
