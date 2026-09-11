<?php

namespace App\Console\Commands;

use App\Marketplace\Reputation\ReputationScorer;
use Illuminate\Console\Command;

/**
 * `market:reputation` — skor satu pihak **menurut jaringan node ini**.
 *
 * Tiga hal yang wajib ikut tercetak, dan bukan sekadar kesopanan:
 * skornya lokal (node lain bisa melihat angka berbeda), reputasi **bukan jaminan**,
 * dan ketiadaan skor **bukan** tanda buruk — penjual baru memang belum punya
 * kesaksian, dan menampilkannya seperti peringatan akan mengunci mereka selamanya
 * (38-reputation-and-trust-graph.md §6).
 */
class MarketReputationCommand extends Command
{
    protected $signature = 'market:reputation {endpoint-id}';

    protected $description = 'Skor reputasi satu pihak menurut jaringan node ini';

    public function handle(ReputationScorer $scorer): int
    {
        $subject = (string) $this->argument('endpoint-id');
        $score = $scorer->scoreFor($subject, time());

        $this->line('Tentang : '.substr($subject, 0, 16).'…');

        if (! $score->hasScore()) {
            $this->line('Skor    : belum ada kesaksian berbobot');
            $this->line('Ini BUKAN tanda buruk — penjual baru memang belum punya kesaksian.');
        } else {
            $this->line(sprintf('Skor    : %+.2f (dari %d kesaksian penuh, %d penyaksi)', $score->score, $score->full, $score->witnesses));
        }

        if ($score->claims > 0) {
            $this->line("Klaim   : {$score->claims} kesaksian sepihak (tak dihitung)".
                ($score->unanswered > 0 ? " — {$score->unanswered} di antaranya menggantung tanpa ditanggapi" : ''));
        }

        $this->newLine();
        $this->warn($score->caveat());

        return self::SUCCESS;
    }
}
