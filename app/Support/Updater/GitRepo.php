<?php

namespace App\Support\Updater;

use Illuminate\Support\Facades\Process;

/**
 * Satu tempat yang tahu cara bertanya kepada git tentang sebuah clone. Tipis dengan
 * sengaja: yang bernilai di sini bukan abstraksinya, melainkan bahwa seluruh perintah
 * git yang dipakai pembaruan terkumpul di satu berkas dan bisa dibaca sekaligus.
 */
class GitRepo
{
    public function __construct(public readonly string $path) {}

    /**
     * Sekali ulang sebelum menyerah: menjalankan banyak fetch berbarengan membuat sebagian
     * koneksi SSH ditolak server, dan yang tertolak muncul di layar sebagai repo yang
     * "tak bisa dihubungi" — tak terbedakan dari remote yang memang mati.
     */
    public function fetch(int $timeout = 120): bool
    {
        foreach ([0, 1] as $percobaan) {
            if ($percobaan > 0) {
                sleep(1);
            }

            if (Process::path($this->path)->timeout($timeout)->run(['git', 'fetch', '--prune'])->successful()) {
                return true;
            }
        }

        return false;
    }

    public function head(): ?string
    {
        return $this->output(['git', 'rev-parse', 'HEAD']);
    }

    /** Cabang yang sedang dipegang, atau null saat HEAD terlepas dari cabang mana pun. */
    public function branch(): ?string
    {
        $branch = $this->output(['git', 'symbolic-ref', '--quiet', '--short', 'HEAD']);

        return $branch !== null && $branch !== '' ? $branch : null;
    }

    /** Commit cabang pelacak jauh, atau null kalau cabang ini memang tak melacak apa pun. */
    public function upstream(): ?string
    {
        return $this->output(['git', 'rev-parse', '@{u}']);
    }

    /** Berapa commit tertinggal dari upstream. */
    public function behind(): int
    {
        $count = $this->output(['git', 'rev-list', '--count', 'HEAD..@{u}']);

        return $count !== null ? (int) $count : 0;
    }

    /**
     * Apakah HEAD leluhur upstream — satu-satunya keadaan yang boleh ditarik otomatis.
     * Riwayat yang menyimpang menuntut keputusan orang, bukan merge yang dijalankan cron.
     */
    public function fastForwardable(): bool
    {
        return Process::path($this->path)
            ->run(['git', 'merge-base', '--is-ancestor', 'HEAD', '@{u}'])
            ->successful();
    }

    public function fastForward(): bool
    {
        return Process::path($this->path)->timeout(120)->run(['git', 'merge', '--ff-only', '@{u}'])->successful();
    }

    /** @return string[] baris `abbrev-hash subjek` untuk commit yang belum ada di sini. */
    public function incoming(int $limit = 10): array
    {
        $log = $this->output(['git', 'log', '--oneline', '--max-count='.$limit, 'HEAD..@{u}']);

        return $log === null || $log === '' ? [] : explode("\n", $log);
    }

    private function output(array $command): ?string
    {
        $result = Process::path($this->path)->run($command);

        return $result->successful() ? trim($result->output()) : null;
    }
}
