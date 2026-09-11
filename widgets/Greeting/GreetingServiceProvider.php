<?php

namespace App\Widgets\Greeting;

use Illuminate\Support\ServiceProvider;

/**
 * Backend paket widget Greeting — di-scan & di-register oleh WidgetManager
 * (app/Widgets/*). Memuat route API (api/greeting/*) untuk pantun harian yang
 * di-generate AI. Frontend-nya di resources/js/widgets/greeting. Tak punya tabel
 * sendiri (cache pantun disimpan di Setting core), jadi tak ada migration.
 */
class GreetingServiceProvider extends ServiceProvider
{
    public function boot(): void
    {
        // Route di luar grup 'web' (seperti route plugin/ai-chat) — dipanggil via fetch,
        // tak butuh sesi/CSRF. Tak ada route-model-binding, jadi tak perlu SubstituteBindings.
        $this->loadRoutesFrom(__DIR__.'/routes.php');
    }
}
