<?php

namespace App\Console\Commands;

use App\Support\ThemePackager;
use Illuminate\Console\Command;
use Throwable;

class ThemeInstallCommand extends Command
{
    protected $signature = 'theme:install {zip} {--force}';

    protected $description = 'Pasang tema dari .zip ke resources/themes (tanpa rebuild — tema di-load runtime)';

    public function handle(): int
    {
        try {
            $result = (new ThemePackager(resource_path('themes')))
                ->install($this->argument('zip'), (bool) $this->option('force'));
        } catch (Throwable $e) {
            $this->error($e->getMessage());

            return self::FAILURE;
        }

        $this->info("Tema '{$result['name']}' ({$result['slug']}) terpasang. Aktifkan lewat DSystem → Tampilan.");

        return self::SUCCESS;
    }
}
