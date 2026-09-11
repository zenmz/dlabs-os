<?php

namespace App\Plugins\DSystem\Mcp\Tools;

use App\Jobs\RebuildAssetsJob;
use Illuminate\Support\Facades\Cache;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;

/**
 * READ. Status rebuild asset setelah install/uninstall widget/plugin (state:
 * queued|running|done|failed), dipoll setelah dsystem.uninstall dipanggil.
 */
class RebuildStatusTool extends Tool
{
    protected string $name = 'dsystem.rebuild_status';

    protected string $description = 'Status rebuild asset frontend setelah install/uninstall widget/plugin (state: queued, running, done, atau failed). Pakai setelah memanggil dsystem.uninstall untuk memantau progresnya.';

    public function handle(Request $request): Response
    {
        return Response::json(Cache::get(RebuildAssetsJob::CACHE_KEY, ['state' => 'idle']));
    }
}
