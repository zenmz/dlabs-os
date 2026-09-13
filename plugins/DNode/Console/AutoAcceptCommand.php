<?php

namespace App\Plugins\DNode\Console;

use App\Plugins\DNode\Models\AutoSender;
use Illuminate\Console\Command;

/**
 * Jalur bootstrap untuk node yang benar-benar tanpa layar. Keputusan per-kiriman diambil
 * di kartu percakapan, tapi node yang belum pernah dipakai orang tak punya kartu untuk
 * diklik — dan node yang terkunci justru yang paling butuh dikirimi paket perbaikan.
 */
class AutoAcceptCommand extends Command
{
    protected $signature = 'dnode:auto-accept {endpoint? : endpoint_id 64-hex} {--remove} {--list}';

    protected $description = 'Terima kiriman paket dari satu endpoint tanpa ditanya lebih dulu';

    public function handle(): int
    {
        if ($this->option('list') || ! $this->argument('endpoint')) {
            $rows = AutoSender::query()->orderBy('id')->get(['endpoint_id', 'label', 'enabled_at']);

            if ($rows->isEmpty()) {
                $this->info('Tak ada pengirim tepercaya — semua kiriman menunggu keputusan.');

                return self::SUCCESS;
            }

            $this->table(['endpoint', 'label', 'sejak'], $rows->map(fn ($r) => [
                $r->endpoint_id, $r->label ?? '—', (string) $r->enabled_at,
            ])->all());

            return self::SUCCESS;
        }

        $endpoint = (string) $this->argument('endpoint');

        if (! preg_match('/^[0-9a-f]{64}$/', $endpoint)) {
            $this->error('endpoint_id harus 64 karakter heksadesimal.');

            return self::FAILURE;
        }

        if ($this->option('remove')) {
            AutoSender::where('endpoint_id', $endpoint)->delete();
            $this->info('Dicabut. Kiriman dari endpoint itu kembali menunggu keputusan.');

            return self::SUCCESS;
        }

        AutoSender::updateOrCreate(['endpoint_id' => $endpoint], ['enabled_at' => now()]);
        $this->warn('Kiriman dari endpoint itu kini dipasang TANPA ditanya, termasuk yang menimpa paket terpasang.');

        return self::SUCCESS;
    }
}
