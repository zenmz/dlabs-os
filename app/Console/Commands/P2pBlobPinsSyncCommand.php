<?php

namespace App\Console\Commands;

use App\Commerce\Order\Models\OrderRecord;
use App\Services\P2pService;
use App\Support\PinnedBlobRegistry;
use Illuminate\Console\Command;
use Throwable;

/**
 * Selaraskan pin blob di daemon dengan apa yang DB ini benar-benar andalkan.
 *
 * Sejak kernel punya kuota+TTL+LRU untuk `incoming/`, byte yang kita andalkan harus dinyatakan
 * lewat pin — kernel tak bisa menebaknya (value doc CRDT terenkripsi, `topic_keys` tak
 * dipersist). Pin di titik tulis (`ReleasePublishService`, `ArtifactFetcher`, `MirrorDirectory`)
 * menutupi byte yang datang SEJAK fitur ini ada. Perintah ini menutupi dua sisanya:
 *
 *  1. **Warisan** — artifact & bukti bayar yang sudah di disk sebelum fitur ini, yang tak pernah
 *     lewat titik tulis mana pun. Inilah kenapa ia dipanggil otomatis dari `p2p:listen` saat
 *     boot: blob warisan punya tenggang adopsi 14 hari di kernel, dan boot pertama sesudah
 *     upgrade jatuh jauh di dalam jendela itu.
 *  2. **Bukti bayar sisi PENJUAL** — `OrderService::ingestPaymentReported()` berjalan saat
 *     byte-nya belum ada (FE yang menariknya belakangan), jadi tak ada titik tulis yang layak.
 *
 * `--prune` default MATI: mencabut pin lebih berbahaya daripada menyisakan pin berlebih. Pin
 * yang tertinggal cuma menahan byte; pin yang salah dicabut membuat byte hilang permanen.
 */
class P2pBlobPinsSyncCommand extends Command
{
    protected $signature = 'p2p:blob-pins:sync
        {--prune : cabut pin untuk blob yang tak lagi dirujuk DB (default: tidak)}
        {--dry-run : tampilkan rencana tanpa menyentuh daemon}';

    protected $description = 'Selaraskan pin blob daemon dengan artifact rilis & bukti bayar di DB';

    public function handle(P2pService $p2p, PinnedBlobRegistry $registry): int
    {
        $wanted = $this->wantedIds($p2p, $registry);
        $current = $this->option('dry-run') ? [] : $p2p->blobPins();

        $missing = array_values(array_diff($wanted, $current));
        $extra = array_values(array_diff($current, $wanted));

        if ($this->option('dry-run')) {
            $this->line('DRY RUN — daemon tak disentuh.');
            $this->line('wajib kebal : '.count($wanted));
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
            'Pin blob selaras: %d wajib kebal, %d baru dipasang, %d berlebih%s.',
            count($wanted),
            count($missing),
            count($extra),
            $this->option('prune') ? " ({$pruned} dicabut)" : ' (dibiarkan, pakai --prune untuk mencabut)',
        ));

        return self::SUCCESS;
    }

    /**
     * Himpunan blob yang DB ini andalkan. Hanya yang byte-nya benar-benar ada — mem-pin id yang
     * tak ada isinya tak salah, tapi membuat angka laporan berbohong tentang apa yang dijaga.
     *
     * @return string[]
     */
    private function wantedIds(P2pService $p2p, PinnedBlobRegistry $registry): array
    {
        $ids = [];

        // Paket mendaftarkan sendiri apa yang ia andalkan — core tak tahu satu
        // pun di antaranya, dan node tanpa paket itu cuma melewatinya.
        foreach ($registry->sources() as $label => $source) {
            try {
                foreach ($source() as $id) {
                    if (is_string($id) && $id !== '' && $p2p->blobHas($id)) {
                        $ids[] = $id;
                    }
                }
            } catch (Throwable $e) {
                $this->warn("Gagal membaca blob yang diandalkan {$label}: ".$e->getMessage());
            }
        }

        try {
            // Dua peran sekaligus: pembeli menyimpan buktinya sendiri, penjual menyimpan bukti
            // yang ia tarik dari pembeli. Keduanya di direktori yang sama.
            foreach (OrderRecord::query()->whereNotNull('payment_reported_json')->cursor() as $order) {
                $id = $order->payment_reported_json['proof_blob_id'] ?? null;
                if (is_string($id) && $id !== '' && $p2p->blobHas($id)) {
                    $ids[] = $id;
                }
            }
        } catch (Throwable $e) {
            $this->warn('Gagal membaca bukti bayar order: '.$e->getMessage());
        }

        return array_values(array_unique($ids));
    }
}
