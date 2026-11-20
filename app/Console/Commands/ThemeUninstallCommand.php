<?php

namespace App\Console\Commands;

use App\Models\Setting;
use App\Support\ThemePackager;
use Illuminate\Console\Command;
use Throwable;

class ThemeUninstallCommand extends Command
{
    protected $signature = 'theme:uninstall {slug} {--force}';

    protected $description = 'Uninstall a theme from resources/themes (deletes the folder)';

    public function handle(): int
    {
        $slug = $this->argument('slug');

        if (! $this->option('force') && ! $this->confirm("Uninstall theme '{$slug}'?")) {
            return self::SUCCESS;
        }

        try {
            (new ThemePackager(resource_path('themes')))->uninstall($slug);
        } catch (Throwable $e) {
            $this->error($e->getMessage());

            return self::FAILURE;
        }

        // Reset to default so the active skin does not point at an orphan <link> (404).
        if (Setting::where('key', 'desktop_skin')->value('value') === $slug) {
            Setting::updateOrCreate(['key' => 'desktop_skin'], ['value' => 'default']);
            $this->line('Active skin reset to default.');
        }

        $this->info("Theme '{$slug}' uninstalled.");

        return self::SUCCESS;
    }
}
