<?php

namespace App\Plugins\DSystem\Mcp\Tools;

use App\Jobs\RebuildAssetsJob;
use Illuminate\Support\Facades\Cache;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;

/** READ. Frontend asset rebuild state (queued|running|done|failed) after an uninstall. */
class RebuildStatusTool extends Tool
{
    protected string $name = 'dsystem.rebuild_status';

    protected string $description = 'Frontend asset rebuild status after a widget/plugin install/uninstall (state: queued, running, done, or failed). Use after calling dsystem.uninstall to track progress.';

    public function handle(Request $request): Response
    {
        return Response::json(Cache::get(RebuildAssetsJob::CACHE_KEY, ['state' => 'idle']));
    }
}
