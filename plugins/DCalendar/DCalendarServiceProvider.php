<?php

namespace App\Plugins\DCalendar;

use App\AgentMesh\Contracts\AvailabilitySource;
use App\Plugins\DCalendar\Support\CurrentBlock;
use Illuminate\Support\ServiceProvider;

class DCalendarServiceProvider extends ServiceProvider
{
    public function register(): void
    {
        // guarded: a core without the agent-mesh presence contract still boots the calendar
        if (interface_exists(AvailabilitySource::class)) {
            $this->app->singleton(AvailabilitySource::class, CurrentBlock::class);
        }
    }

    public function boot(): void
    {
        $this->loadRoutesFrom(__DIR__.'/routes.php');
        $this->loadMigrationsFrom(__DIR__.'/database/migrations');
        $this->loadTranslationsFrom(__DIR__.'/lang', 'dcalendar');
    }
}
