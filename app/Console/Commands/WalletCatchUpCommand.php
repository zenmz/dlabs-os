<?php

namespace App\Console\Commands;

use App\Console\Commands\Concerns\ResolvesFeedBootstrapMembers;
use App\Services\P2pService;
use App\Wallet\WalletNode;
use Illuminate\Console\Command;

/**
 * Catch-up inventory untuk kedua feed pool — pemicu KEDUA ke pipeline yang sama
 * dengan `WalletFeedIngestListener`, bukan jalur ingest terpisah.
 *
 * `feedSubscribe()` dipanggil lebih dulu dengan `members` bootstrap, dan itu
 * bukan formalitas: `ensure_subscribed` daemon short-circuit permanen begitu
 * topic ada di petanya, jadi subscribe PERTAMA yang tanpa bootstrap membuat
 * node jadi "pulau" di topic itu selama daemon hidup — bukan sekadar lambat.
 * Kelas bug yang sama sudah pernah menggigit `license:catch-up` dan
 * `catalog:catch-up`.
 *
 * Urutan feed-nya disengaja: **directory dulu, ledger belakangan**. Block yang
 * masuk sebelum directory-nya ada akan ditolak aturan #6 (member/binding tak
 * dikenal), dan penolakan itu benar tapi mubazir — cukup dihindari dengan
 * menarik yang menjelaskan sebelum yang dijelaskan.
 */
class WalletCatchUpCommand extends Command
{
    use ResolvesFeedBootstrapMembers;

    protected $signature = 'dwallet:catch-up
        {--peer=* : endpoint_id peer bootstrap eksplisit (boleh diulang) — default: semua kontak dikenal}';

    protected $description = 'Tarik event feed DWallet (directory + ledger) yang belum ada di store lokal';

    public function handle(P2pService $p2p, WalletNode $node): int
    {
        $members = $this->resolveFeedBootstrapMembers($p2p, $this->option('peer'));
        $now = time();

        $directoryPipeline = $node->directoryPipeline();
        $ledgerPipeline = $node->ledgerPipeline();

        $counts = [];

        foreach ([$node->directoryFeedId(), $node->ledgerFeedId()] as $feedId) {
            $p2p->feedSubscribe($feedId, $members);

            $inventory = $p2p->feedInventory($feedId);
            $tally = ['valid' => 0, 'quarantined' => 0, 'duplicate' => 0, 'invalid' => 0];

            foreach ($inventory as $item) {
                $eventId = $item['event_id'] ?? null;

                if ($eventId === null) {
                    continue;
                }

                $full = $p2p->feedGet($feedId, $eventId);
                $envelope = is_array($full['payload'] ?? null) ? $full['payload'] : [];

                // Dibandingkan ke feed_id node ini sendiri, bukan ditebak dari
                // bentuk stringnya: `feed_id` adalah HASH (syarat kernel), jadi
                // tak ada pola yang bisa dibaca dari namanya.
                $result = $feedId === $node->directoryFeedId()
                    ? $directoryPipeline->ingest($envelope, $now)
                    : $ledgerPipeline->ingest($envelope, $now);

                $tally[$result->outcome->value]++;
            }

            if ($inventory !== []) {
                $node->freshness()->record($feedId, $now);
            }

            $counts[$feedId] = $tally;
        }

        // Reprocess SESUDAH kedua feed ditarik: kunci epoch dan induk block
        // sering baru tiba di putaran yang sama, dan memutar ulang di tengah
        // cuma memindahkan pekerjaan tanpa membukanya.
        $released = $directoryPipeline->reprocessQuarantine($now) + $ledgerPipeline->reprocessQuarantine($now);

        foreach ($counts as $feedId => $tally) {
            $this->info(sprintf(
                '%s — %d valid, %d karantina, %d duplikat, %d ditolak',
                $feedId, $tally['valid'], $tally['quarantined'], $tally['duplicate'], $tally['invalid'],
            ));
        }

        $this->info("Karantina yang terbuka pada putaran ini: {$released}.");

        return self::SUCCESS;
    }
}
