<?php

namespace App\Console\Commands;

use App\Services\P2pService;
use Illuminate\Console\Command;

class P2pMailboxCompactCommand extends Command
{
    protected $signature = 'p2p:mailbox-compact
                            {--dry-run : Hitung pembersihan tanpa menghapus berkas fisik}
                            {--max-age-hours=72 : Batas usia pesan tertahan dalam jam sebelum dipangkas}';

    protected $description = 'Kompaksi dan pembersihan pesan mailbox store-and-forward yang kadaluarsa atau usang di disk';

    public function handle(P2pService $p2p): int
    {
        $dryRun = (bool) $this->option('dry-run');
        $maxAgeHours = (int) $this->option('max-age-hours');

        $this->info($dryRun
            ? "Menganalisis kompaksi mailbox (dry-run, max-age: {$maxAgeHours} jam)..."
            : "Menjalankan kompaksi antrean mailbox (max-age: {$maxAgeHours} jam)..."
        );

        $result = $p2p->mailboxCompact($maxAgeHours, $dryRun);

        $this->table(
            ['Metrik', 'Nilai'],
            [
                ['Mode', $result['dry_run'] ? 'Dry-Run (Simulasi)' : 'Live Execution'],
                ['Berkas Dipangkas', (string) $result['files_removed']],
                ['Kapasitas Dibebaskan', $result['bytes_freed_formatted']],
                ['Sisa Antrean Outbox', (string) $result['remaining_outbox']],
                ['Sisa Antrean Inbox', (string) $result['remaining_inbox']],
            ]
        );

        if (! $dryRun && $result['files_removed'] > 0) {
            $this->info("Kompaksi berhasil: {$result['files_removed']} berkas dibersihkan ({$result['bytes_freed_formatted']} dibebaskan).");
        } else {
            $this->line('Antrean mailbox dalam kondisi optimal.');
        }

        return self::SUCCESS;
    }
}
