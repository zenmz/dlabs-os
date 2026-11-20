<?php

namespace App\Plugins\DCalendar;

use App\AgentMesh\Contracts\AvailabilitySource;
use App\AgentMesh\Policy\PolicyGates;
use App\AgentMesh\Registry\AgentRegistry;
use App\Plugins\DCalendar\Support\CalendarAgent;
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
        // the card exists only where core runs the agent mesh; registering on resolve avoids depending on provider order
        if (class_exists(AgentRegistry::class)) {
            $this->callAfterResolving(AgentRegistry::class, fn (AgentRegistry $registry) => $this->app->make(CalendarAgent::class)->register($registry, $this->app->make(PolicyGates::class)));
        }
    }

    public function boot(): void
    {
        $this->loadRoutesFrom(__DIR__.'/routes.php');
        $this->loadMigrationsFrom(__DIR__.'/database/migrations');
        $this->loadTranslationsFrom(__DIR__.'/lang', 'dcalendar');
    }
}
