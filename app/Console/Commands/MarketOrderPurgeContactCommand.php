<?php

namespace App\Console\Commands;

use App\Marketplace\Order\ContactRetention;
use App\Marketplace\Order\ContactStore;
use Illuminate\Console\Command;

/**
 * `market:order:purge-contact` — buang alamat & kontak yang sudah lewat masa simpan
 * (52-marketplace/10-fulfillment-and-disputes.md §3: "jangan simpan selamanya untuk
 * riwayat").
 *
 * Yang dibuang hanya isinya; `contact_hash` di bukti pengiriman tetap hidup, jadi
 * sengketa lama masih bisa dibuktikan tanpa alamat siapa pun masih tersimpan.
 *
 * Manual, bukan terjadwal — repo ini belum punya pola scheduler untuk hal semacam
 * ini, dan penghapusan data lebih baik dijalankan sadar daripada diam-diam.
 */
class MarketOrderPurgeContactCommand extends Command
{
    protected $signature = 'market:order:purge-contact
        {--order= : buang paksa satu pesanan, tanpa menunggu masa simpan habis}
        {--dry-run : tampilkan yang akan dibuang, jangan hapus}';

    protected $description = 'Buang alamat/kontak pesanan yang sudah lewat masa simpan '.(ContactRetention::WINDOW_SECS / 86400).' hari';

    public function handle(ContactStore $contacts): int
    {
        $now = time();

        if ($order = $this->option('order')) {
            if ($this->option('dry-run')) {
                $this->line("Akan menghapus seluruh kontak pesanan {$order}.");

                return self::SUCCESS;
            }

            $this->info($contacts->purgeOrder($order).' baris kontak dibuang untuk pesanan '.$order.'.');

            return self::SUCCESS;
        }

        $due = $contacts->due($now);

        if ($due === []) {
            $this->line('Tak ada kontak yang sudah lewat masa simpan.');

            return self::SUCCESS;
        }

        foreach ($due as $row) {
            $this->line("· {$row['order_id']} ({$row['role']}) — jatuh tempo ".date('Y-m-d', $row['purge_after']));
        }

        if ($this->option('dry-run')) {
            $this->line(count($due).' baris akan dibuang. Jalankan tanpa --dry-run untuk menghapus.');

            return self::SUCCESS;
        }

        $this->info($contacts->purgeExpired($now).' baris kontak dibuang. Komitmen hash di bukti pengiriman tetap utuh.');

        return self::SUCCESS;
    }
}
