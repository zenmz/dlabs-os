<?php

namespace App\Console\Commands;

use App\Marketplace\Store\Models\StoredTradeReceipt;
use App\Marketplace\Store\ReputationStore;
use App\Services\P2pService;
use Illuminate\Console\Command;
use Throwable;

/**
 * `market:receipt:list` — kesaksian yang tersimpan di node ini.
 *
 * Kolom STATUS sengaja membedakan tiga hal yang gampang dikira sama: `penuh`
 * (diakui kedua pihak, dihitung), `klaim` (sepihak, tak dihitung), dan `menggantung`
 * (sepihak & sudah lewat masa tenggang tanpa ditanggapi).
 */
class MarketReceiptListCommand extends Command
{
    protected $signature = 'market:receipt:list
        {--subject= : kesaksian TENTANG satu endpoint}
        {--mine : kesaksian yang kamu terbitkan sendiri}';

    protected $description = 'Tampilkan kesaksian transaksi yang tersimpan di node ini';

    public function handle(ReputationStore $store, P2pService $p2p): int
    {
        $now = time();

        if ($subject = $this->option('subject')) {
            $rows = $store->about($subject);
        } elseif ($this->option('mine')) {
            try {
                $rows = $store->issuedBy($p2p->endpointId());
            } catch (Throwable $e) {
                $this->error('endpoint_id node ini tak terbaca: '.$e->getMessage());

                return self::FAILURE;
            }
        } else {
            $rows = StoredTradeReceipt::query()->orderByDesc('completed_at')->get()->all();
        }

        if ($rows === []) {
            $this->line('Belum ada kesaksian tersimpan.');

            return self::SUCCESS;
        }

        $this->table(
            ['RECEIPT', 'STATUS', 'HASIL', 'NILAI', 'PENYAKSI', 'TENTANG'],
            array_map(fn (StoredTradeReceipt $r) => [
                substr($r->receipt_id, 0, 8).'…',
                $r->has_countersignature ? 'penuh' : ($r->isUnanswered($now) ? 'menggantung' : 'klaim'),
                $r->outcome,
                $r->rating ?? '—',
                substr($r->witness_endpoint_id, 0, 10).'…',
                substr($r->subject_endpoint_id, 0, 10).'…',
            ], $rows),
        );

        $this->line('Hanya kesaksian "penuh" yang ikut dihitung. Klaim sepihak ditampilkan, tapi berbobot nol.');

        return self::SUCCESS;
    }
}
