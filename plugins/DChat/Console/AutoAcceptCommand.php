<?php

namespace App\Plugins\DChat\Console;

use App\Plugins\DChat\Models\AutoSender;
use Illuminate\Console\Command;

/** Bootstrap path for headless nodes, which have no card to click on. */
class AutoAcceptCommand extends Command
{
    protected $signature = 'dchat:auto-accept {endpoint? : endpoint_id 64-hex} {--remove} {--list}';

    protected $description = 'Terima kiriman paket dari satu endpoint tanpa ditanya lebih dulu';

    public function handle(): int
    {
        if ($this->option('list') || ! $this->argument('endpoint')) {
            $rows = AutoSender::query()->orderBy('id')->get(['endpoint_id', 'label', 'enabled_at']);

            if ($rows->isEmpty()) {
                $this->info('No trusted senders — every transfer waits for a decision.');

                return self::SUCCESS;
            }

            $this->table(['endpoint', 'label', 'sejak'], $rows->map(fn ($r) => [
                $r->endpoint_id, $r->label ?? '—', (string) $r->enabled_at,
            ])->all());

            return self::SUCCESS;
        }

        $endpoint = (string) $this->argument('endpoint');

        if (! preg_match('/^[0-9a-f]{64}$/', $endpoint)) {
            $this->error('endpoint_id must be 64 hex characters.');

            return self::FAILURE;
        }

        if ($this->option('remove')) {
            AutoSender::where('endpoint_id', $endpoint)->delete();
            $this->info('Revoked. Transfers from that endpoint wait for a decision again.');

            return self::SUCCESS;
        }

        AutoSender::updateOrCreate(['endpoint_id' => $endpoint], ['enabled_at' => now()]);
        $this->warn('Transfers from that endpoint are now installed WITHOUT asking, including ones that overwrite an installed package.');

        return self::SUCCESS;
    }
}
