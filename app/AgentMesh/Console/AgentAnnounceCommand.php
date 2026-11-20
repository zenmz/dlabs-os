<?php

namespace App\AgentMesh\Console;

use App\AgentMesh\Mesh\AgentCardAnnouncer;
use Illuminate\Console\Command;

class AgentAnnounceCommand extends Command
{
    protected $signature = 'agent:announce {--force : Announce even when the cards did not change}';

    protected $description = 'Send this node\'s agent cards to every member of every shared project';

    public function handle(AgentCardAnnouncer $announcer): int
    {
        if ($this->option('force')) {
            $failed = $announcer->announceAll();
            $this->info('Announced to '.count($announcer->allPeers()).' peer(s); failed: '.count($failed).'.');

            return self::SUCCESS;
        }

        $this->info($announcer->announceIfChanged() ? 'Cards changed; announced.' : 'Cards unchanged.');

        return self::SUCCESS;
    }
}
