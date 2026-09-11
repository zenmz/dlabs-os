<?php

namespace App\Console\Commands;

use App\Support\ThemePackager;
use Illuminate\Console\Command;
use Throwable;

class ThemePackCommand extends Command
{
    protected $signature = 'theme:pack {slug} {--output=}';

    protected $description = 'Bungkus tema resources/themes/{slug} jadi .zip yang bisa dishare';

    public function handle(): int
    {
        $slug = $this->argument('slug');
        $output = $this->option('output') ?: storage_path("app/theme-exports/{$slug}.zip");

        try {
            $path = (new ThemePackager(resource_path('themes')))->pack($slug, $output);
        } catch (Throwable $e) {
            $this->error($e->getMessage());

            return self::FAILURE;
        }

        $this->info("Tema '{$slug}' dibungkus → {$path}");

        return self::SUCCESS;
    }
}
