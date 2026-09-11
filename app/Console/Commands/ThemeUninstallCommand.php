<?php

namespace App\Console\Commands;

use App\Models\Setting;
use App\Support\ThemePackager;
use Illuminate\Console\Command;
use Throwable;

class ThemeUninstallCommand extends Command
{
    protected $signature = 'theme:uninstall {slug} {--force}';

    protected $description = 'Copot tema dari resources/themes (hapus folder)';

    public function handle(): int
    {
        $slug = $this->argument('slug');

        if (! $this->option('force') && ! $this->confirm("Copot tema '{$slug}'?")) {
            return self::SUCCESS;
        }

        try {
            (new ThemePackager(resource_path('themes')))->uninstall($slug);
        } catch (Throwable $e) {
            $this->error($e->getMessage());

            return self::FAILURE;
        }

        // Kalau tema yang dicopot sedang aktif, balikkan skin ke default supaya
        // tak menunjuk <link> yatim (404).
        if (Setting::where('key', 'desktop_skin')->value('value') === $slug) {
            Setting::updateOrCreate(['key' => 'desktop_skin'], ['value' => 'default']);
            $this->line('Skin aktif dikembalikan ke default.');
        }

        $this->info("Tema '{$slug}' dicopot.");

        return self::SUCCESS;
    }
}
