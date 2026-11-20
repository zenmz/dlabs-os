<?php

namespace App\Console\Commands;

use App\Commerce\Order\Models\OrderRecord;
use App\Services\P2pService;
use App\Support\PinnedBlobRegistry;
use Illuminate\Console\Command;
use Throwable;

/** `--prune` is off by default: a stray pin only holds bytes, a wrongly removed pin loses them for good. */
class P2pBlobPinsSyncCommand extends Command
{
    protected $signature = 'p2p:blob-pins:sync
        {--prune : remove pins for blobs the DB no longer references (default: no)}
        {--dry-run : show the plan without touching the daemon}';

    protected $description = 'Align daemon blob pins with release artifacts and payment proofs in the DB';

    public function handle(P2pService $p2p, PinnedBlobRegistry $registry): int
    {
        $wanted = $this->wantedIds($p2p, $registry);
        $current = $this->option('dry-run') ? [] : $p2p->blobPins();

        $missing = array_values(array_diff($wanted, $current));
        $extra = array_values(array_diff($current, $wanted));

        if ($this->option('dry-run')) {
            $this->line('DRY RUN — daemon untouched.');
            $this->line('must keep    : '.count($wanted));
            foreach ($wanted as $id) {
                $this->line("  pin   {$id}");
            }

            return self::SUCCESS;
        }

        foreach ($missing as $id) {
            $p2p->blobPin($id);
        }

        $pruned = 0;
        if ($this->option('prune')) {
            foreach ($extra as $id) {
                $p2p->blobPin($id, false);
                $pruned++;
            }
        }

        $this->info(sprintf(
            'Blob pins aligned: %d required, %d newly pinned, %d extra%s.',
            count($wanted),
            count($missing),
            count($extra),
            $this->option('prune') ? " ({$pruned} removed)" : ' (left in place, use --prune to remove)',
        ));

        return self::SUCCESS;
    }

    /**
     * Only blobs whose bytes exist, so the report does not overstate what is protected.
     *
     * @return string[]
     */
    private function wantedIds(P2pService $p2p, PinnedBlobRegistry $registry): array
    {
        $ids = [];

        // Packages register what they rely on; core knows none of them.
        foreach ($registry->sources() as $label => $source) {
            try {
                foreach ($source() as $id) {
                    if (is_string($id) && $id !== '' && $p2p->blobHas($id)) {
                        $ids[] = $id;
                    }
                }
            } catch (Throwable $e) {
                $this->warn("Failed to read blobs relied on by {$label}: ".$e->getMessage());
            }
        }

        try {
            // Buyer keeps its own proof, seller keeps the proof pulled from the buyer; same directory.
            foreach (OrderRecord::query()->whereNotNull('payment_reported_json')->cursor() as $order) {
                $id = $order->payment_reported_json['proof_blob_id'] ?? null;
                if (is_string($id) && $id !== '' && $p2p->blobHas($id)) {
                    $ids[] = $id;
                }
            }
        } catch (Throwable $e) {
            $this->warn('Failed to read order payment proofs: '.$e->getMessage());
        }

        return array_values(array_unique($ids));
    }
}
