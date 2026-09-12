<?php

namespace App\Support;

/**
 * Registry sumber blob yang WAJIB tetap dipin di daemon, lintas paket. Core
 * (`p2p:blob-pins:sync`) mengagregasi tanpa hard-dependency ke paket mana pun —
 * tiap paket mendaftarkan sumbernya di `boot()` provider masing-masing. Pola
 * sejajar {@see McpToolRegistry}.
 *
 * Sumber mengembalikan id blob yang DB paket itu andalkan; command yang
 * menyaring mana yang benar-benar ada di daemon, jadi sumber tak perlu tahu
 * soal P2P sama sekali.
 *
 * Singleton (di-bind di AppServiceProvider). Di Octane, provider paket boot
 * sekali per worker → registry terisi sekali & bertahan selama worker hidup.
 */
class PinnedBlobRegistry
{
    /** @var array<string, callable(): iterable<string>> */
    private array $sources = [];

    /** @param  callable(): iterable<string>  $source */
    public function register(string $label, callable $source): void
    {
        $this->sources[$label] = $source;
    }

    /** @return array<string, callable(): iterable<string>> */
    public function sources(): array
    {
        return $this->sources;
    }
}
