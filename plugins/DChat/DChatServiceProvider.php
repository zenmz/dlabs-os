<?php

namespace App\Plugins\DChat;

use App\Events\P2pInboundEvent;
use App\Plugins\DChat\Console\AutoAcceptCommand;
use App\Plugins\DChat\Listeners\GroupMailboxFoldListener;
use App\Plugins\DChat\Listeners\PackageTransferListener;
use App\Plugins\DChat\Support\PushedBlobs;
use App\Support\PinnedBlobRegistry;
use Illuminate\Support\Facades\Event;
use Illuminate\Support\ServiceProvider;

class DChatServiceProvider extends ServiceProvider
{
    public function boot(): void
    {
        $this->loadRoutesFrom(__DIR__.'/routes.php');
        $this->loadMigrationsFrom(__DIR__.'/database/migrations');
        $this->loadTranslationsFrom(__DIR__.'/lang', 'dchat');

        Event::listen(P2pInboundEvent::class, PackageTransferListener::class);
        Event::listen(P2pInboundEvent::class, GroupMailboxFoldListener::class);

        if ($this->app->runningInConsole()) {
            $this->commands([AutoAcceptCommand::class]);
        }

        // Byte artefak kiriman yang belum tuntas perlu di-pin; tanpa itu housekeeping kernel
        // (kuota + TTL + LRU direktori `incoming/`) bisa menghapusnya sebelum penerima menariknya.
        $this->app->make(PinnedBlobRegistry::class)->register(
            'artefak kiriman paket DChat',
            fn () => PushedBlobs::inFlight(),
        );
    }
}
