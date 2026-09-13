<?php

namespace App\Console\Commands;

use Illuminate\Console\Command;
use Illuminate\Support\Facades\Process;

/**
 * Muat ulang proses residen `p2p:listen`.
 *
 * Paket yang baru dipasang mendaftarkan listener mailbox-nya di service provider, dan
 * `p2p:listen` sudah boot sebelum paket itu ada — jadi frame untuk `app` miliknya
 * diuras lalu di-ACK tanpa ada yang menanganinya, permanen. Ini paling sering
 * mengenai paket yang dipasang DARI JAUH: pengirimnya justru yang menunggu balasan.
 *
 * Runner-nya berbeda per mesin dan core tak boleh mengandaikan salah satunya, jadi
 * jalur yang tersedia dicoba berurutan dan tak ada satu pun bukan kegagalan — node
 * tanpa P2P tetap harus bisa memasang paket.
 */
class P2pListenReload extends Command
{
    protected $signature = 'p2p:listen-reload';

    protected $description = 'Muat ulang proses residen p2p:listen supaya listener paket baru ikut aktif';

    public function handle(): int
    {
        if ($this->viaSupervisor() || $this->viaLaunchd()) {
            return self::SUCCESS;
        }

        $this->line('p2p:listen-reload — tak ada runner yang memegang p2p:listen di mesin ini, dilewati.');

        return self::SUCCESS;
    }

    private function viaSupervisor(): bool
    {
        $result = Process::timeout(30)->run('supervisorctl restart p2plisten');

        if ($result->successful()) {
            $this->info('p2p:listen-reload — supervisor: p2plisten dimuat ulang.');

            return true;
        }

        return false;
    }

    private function viaLaunchd(): bool
    {
        $home = $_SERVER['HOME'] ?? getenv('HOME') ?: '';
        $plists = $home ? glob($home.'/Library/LaunchAgents/*p2p-listen*.plist') : [];

        if (! $plists) {
            return false;
        }

        $label = basename($plists[0], '.plist');
        // `$(id -u)` dibiarkan shell yang mengurai: ext-posix tak dijamin ada, dan
        // perintah berbentuk string di Process memang dijalankan lewat shell.
        $result = Process::timeout(30)->run("launchctl kickstart -k gui/$(id -u)/{$label}");

        if ($result->successful()) {
            $this->info("p2p:listen-reload — launchd: {$label} dimuat ulang.");

            return true;
        }

        return false;
    }
}
