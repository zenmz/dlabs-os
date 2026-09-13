<?php

namespace App\Support;

/**
 * Registry direktori yang boleh dijelajahi perkakas kode, lintas paket.
 *
 * Ada karena "repo mana yang sah dibuka" tak lagi hanya dijawab tabel `projects`:
 * sebuah project DProject yang diterima dari node lain punya repo hasil clone yang
 * TIDAK terdaftar di sana (`projects.domain` unique — itu model rasa DWebEnv, dan
 * menciptakan baris domain palsu cuma untuk mendaftarkan repo adalah penyalahgunaan
 * skema). DCode membaca registry ini di samping sumbernya sendiri.
 *
 * Arah dependensinya yang jadi intinya: inti tak boleh `use App\Plugins\*`
 * (ADR-003), dan DCode tak boleh `use App\Plugins\DProject\*` — paket harus bisa
 * dicopot sendiri-sendiri. Registry di inti membuat keduanya tak saling kenal.
 * Pola sejajar {@see PinnedBlobRegistry} dan {@see McpToolRegistry}.
 *
 * Sumber mengembalikan PATH absolut. Yang memvalidasi keberadaan, me-`realpath`,
 * dan menutup path-traversal tetap pembacanya (`PathGuard`) — sumber tak perlu tahu
 * aturan penjagaannya, dan mendaftarkan path yang sudah lenyap bukan galat.
 *
 * Singleton (di-bind di AppServiceProvider). Di Octane, provider paket boot sekali
 * per worker → registry terisi sekali & bertahan selama worker hidup.
 */
class CodeRootRegistry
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

    /**
     * Path dari seluruh sumber, tanpa duplikat. Sumber yang melempar DILEWATI:
     * satu paket yang tabelnya belum ter-migrasi tak boleh membuat file explorer
     * kehilangan seluruh root-nya.
     *
     * @return array<int, string>
     */
    public function paths(): array
    {
        $paths = [];

        foreach ($this->sources as $source) {
            try {
                foreach ($source() as $path) {
                    $path = (string) $path;

                    if ($path !== '') {
                        $paths[$path] = true;
                    }
                }
            } catch (\Throwable) {
                continue;
            }
        }

        return array_keys($paths);
    }
}
