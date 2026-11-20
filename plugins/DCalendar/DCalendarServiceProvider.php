<?php

namespace App\Plugins\DCalendar;

use Illuminate\Support\ServiceProvider;

class DCalendarServiceProvider extends ServiceProvider
{
    public function boot(): void
    {
        $this->loadRoutesFrom(__DIR__.'/routes.php');
        $this->loadMigrationsFrom(__DIR__.'/database/migrations');
        $this->loadTranslationsFrom(__DIR__.'/lang', 'dcalendar');
    }
}
