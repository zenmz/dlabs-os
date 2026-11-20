<?php

namespace App\Widgets\Greeting;

use Illuminate\Support\ServiceProvider;

class GreetingServiceProvider extends ServiceProvider
{
    public function boot(): void
    {
        // outside the 'web' group: called via fetch, needs no session/CSRF
        $this->loadRoutesFrom(__DIR__.'/routes.php');
    }
}
