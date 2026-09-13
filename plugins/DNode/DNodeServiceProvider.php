<?php

namespace App\Plugins\DNode;

use App\Events\P2pInboundEvent;
use App\Plugins\DNode\Console\AutoAcceptCommand;
use App\Plugins\DNode\Listeners\DNodeMailboxListener;
use App\Plugins\DNode\Support\PushedBlobs;
use App\Support\PinnedBlobRegistry;
use Illuminate\Support\Facades\Event;
use Illuminate\Support\ServiceProvider;

class DNodeServiceProvider extends ServiceProvider
{
    public function boot(): void
    {
        $this->loadRoutesFrom(__DIR__.'/routes.php');
        $this->loadMigrationsFrom(__DIR__.'/database/migrations');
        $this->loadTranslationsFrom(__DIR__.'/lang', 'dnode');

        Event::listen(P2pInboundEvent::class, DNodeMailboxListener::class);

        if ($this->app->runningInConsole()) {
            $this->commands([AutoAcceptCommand::class]);
        }

        // Byte artefak yang kirimannya belum tuntas WAJIB dinyatakan, kalau tidak
        // housekeeping kernel (kuota + TTL + LRU direktori `incoming/`) menyapunya
        // di tengah jalan dan penerima menarik blob yang sudah tak ada di mana pun.
        $this->app->make(PinnedBlobRegistry::class)->register(
            'artefak kiriman DNode',
            fn () => PushedBlobs::inFlight(),
        );
    }
}
