<?php

namespace App\Plugins\DChat;

use App\Events\P2pInboundEvent;
use App\Plugins\DChat\Console\AutoAcceptCommand;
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

        if ($this->app->runningInConsole()) {
            $this->commands([AutoAcceptCommand::class]);
        }

        // Byte artefak yang kirimannya belum tuntas WAJIB dinyatakan, kalau tidak
        // housekeeping kernel (kuota + TTL + LRU direktori `incoming/`) menyapunya
        // di tengah jalan dan penerima menarik blob yang sudah tak ada di mana pun.
        $this->app->make(PinnedBlobRegistry::class)->register(
            'artefak kiriman paket DChat',
            fn () => PushedBlobs::inFlight(),
        );
    }
}
