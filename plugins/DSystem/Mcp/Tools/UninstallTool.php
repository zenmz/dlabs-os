<?php

namespace App\Plugins\DSystem\Mcp\Tools;

use App\Jobs\RebuildAssetsJob;
use App\Plugins\DSystem\Support\DSystemInventory;
use App\Support\PluginPackager;
use Illuminate\Contracts\JsonSchema\JsonSchema;
use Illuminate\Support\Facades\Artisan;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;
use Throwable;

/** DESTRUCTIVE, requires confirm:true. Mirrors DSystemController::uninstall; the asset rebuild is async, poll dsystem.rebuild_status. */
class UninstallTool extends Tool
{
    protected string $name = 'dsystem.uninstall';

    protected string $description = 'DESTRUKTIF — copot widget/plugin (hapus file dari disk; purge=true sekalian rollback migrasi & drop tabelnya). WAJIB confirm:true. Rebuild asset frontend berjalan async setelahnya — pantau lewat dsystem.rebuild_status.';

    public function schema(JsonSchema $schema): array
    {
        return [
            'type' => $schema->string()->description('widget or plugin.')->required(),
            'slug' => $schema->string()->description('Slug of the widget/plugin to uninstall.')->required(),
            'purge' => $schema->boolean()->description('Default false. If true, migrations are rolled back (tables dropped) before files are removed.'),
            'confirm' => $schema->boolean()->description('Must be true to confirm this destructive action.')->required(),
        ];
    }

    public function handle(Request $request, DSystemInventory $inventory, PluginPackager $packager): Response
    {
        $type = trim((string) $request->get('type'));
        $slug = trim((string) $request->get('slug'));
        $purge = (bool) $request->get('purge');

        if (! in_array($type, ['widget', 'plugin'], true)) {
            return Response::error("Invalid type: '{$type}'. Use widget or plugin.");
        }

        $item = $inventory->find($type, $slug);
        if ($item === null) {
            return Response::error("{$type} '{$slug}' is not installed.");
        }

        if (! $item['removable']) {
            return Response::error('DSystem cannot uninstall itself.');
        }

        if (! $request->get('confirm')) {
            return Response::error('This action is destructive. Set confirm:true to confirm execution.');
        }

        $packageDir = $this->packageDir($item);

        if ($purge && $item['hasMigrations']) {
            $rel = str_replace(base_path().DIRECTORY_SEPARATOR, '', $packageDir.'/database/migrations');

            try {
                Artisan::call('migrate:reset', ['--path' => $rel, '--force' => true]);
            } catch (Throwable $e) {
                return Response::error('Gagal rollback migrasi: '.$e->getMessage());
            }
        }

        $packager->remove($packageDir);

        RebuildAssetsJob::enqueue("uninstall {$type}:{$slug}");

        return Response::json([
            'ok' => true,
            'type' => $type,
            'slug' => $slug,
            'message' => "'{$slug}' dicopot. Rebuild asset di-antre — pantau lewat dsystem.rebuild_status.",
        ]);
    }

    /** Installed package folder: one directory holding backend, frontend and daemon. */
    private function packageDir(array $item): string
    {
        $root = $item['type'] === 'widget' ? 'widgets' : 'plugins';

        return base_path("{$root}/{$item['backend']}");
    }
}
