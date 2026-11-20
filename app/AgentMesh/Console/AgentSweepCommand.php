<?php

namespace App\AgentMesh\Console;

use App\AgentMesh\Sweeper\AgentMeshSweeper;
use Illuminate\Console\Command;

class AgentSweepCommand extends Command
{
    protected $signature = 'agent:sweep';

    protected $description = 'Run agent-mesh housekeeping once: retries, expiry, unsent replies, thread clocks, log retention';

    public function handle(AgentMeshSweeper $sweeper): int
    {
        foreach ($sweeper->tick() as $name => $count) {
            $this->line(str_pad($name, 18).' '.$count);
        }

        return self::SUCCESS;
    }
}
