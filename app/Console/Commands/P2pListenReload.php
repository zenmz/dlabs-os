<?php

namespace App\Console\Commands;

use Illuminate\Console\Command;
use Illuminate\Support\Facades\Process;

/** Without a reload, a freshly installed package's mailbox frames are drained and ACKed unhandled; finding no runner is not a failure. */
class P2pListenReload extends Command
{
    protected $signature = 'p2p:listen-reload';

    protected $description = 'Reload the resident p2p:listen process so new package listeners become active';

    public function handle(): int
    {
        if ($this->viaSupervisor() || $this->viaLaunchd()) {
            return self::SUCCESS;
        }

        $this->line('p2p:listen-reload — no runner holds p2p:listen on this machine, skipped.');

        return self::SUCCESS;
    }

    private function viaSupervisor(): bool
    {
        $result = Process::timeout(30)->run('supervisorctl restart p2plisten');

        if ($result->successful()) {
            $this->info('p2p:listen-reload — supervisor: p2plisten reloaded.');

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
        // `$(id -u)` is left to the shell: ext-posix is not guaranteed.
        $result = Process::timeout(30)->run("launchctl kickstart -k gui/$(id -u)/{$label}");

        if ($result->successful()) {
            $this->info("p2p:listen-reload — launchd: {$label} reloaded.");

            return true;
        }

        return false;
    }
}
