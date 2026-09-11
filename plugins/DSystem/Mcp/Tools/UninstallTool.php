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

/**
 * AKSI DESTRUKTIF, wajib confirm:true. Copot widget/plugin (hapus file; purge=true sekalian
 * rollback migrasi/drop tabel). Replikasi logic DSystemController::uninstall persis (guard
 * item ada + removable, migrate:reset kalau purge, packager->remove(), lalu antre rebuild
 * asset — RebuildAssetsJob sudah async, dipoll via dsystem.rebuild_status).
 */
class UninstallTool extends Tool
{
    protected string $name = 'dsystem.uninstall';

    protected string $description = 'DESTRUKTIF — copot widget/plugin (hapus file dari disk; purge=true sekalian rollback migrasi & drop tabelnya). WAJIB confirm:true. Rebuild asset frontend berjalan async setelahnya — pantau lewat dsystem.rebuild_status.';

    public function schema(JsonSchema $schema): array
    {
        return [
            'type' => $schema->string()->description('widget atau plugin.')->required(),
            'slug' => $schema->string()->description('Slug widget/plugin yang mau dicopot.')->required(),
            'purge' => $schema->boolean()->description('Default false. Kalau true, migrasi di-rollback (tabel di-drop) sebelum file dihapus.'),
            'confirm' => $schema->boolean()->description('Wajib true untuk konfirmasi aksi destruktif ini.')->required(),
        ];
    }

    public function handle(Request $request, DSystemInventory $inventory, PluginPackager $packager): Response
    {
        $type = trim((string) $request->get('type'));
        $slug = trim((string) $request->get('slug'));
        $purge = (bool) $request->get('purge');

        if (! in_array($type, ['widget', 'plugin'], true)) {
            return Response::error("Type tidak valid: '{$type}'. Pakai widget atau plugin.");
        }

        $item = $inventory->find($type, $slug);
        if ($item === null) {
            return Response::error("{$type} '{$slug}' tidak terpasang.");
        }

        if (! $item['removable']) {
            return Response::error('DSystem tidak bisa mencopot dirinya sendiri.');
        }

        if (! $request->get('confirm')) {
            return Response::error('Aksi ini destruktif. Set confirm:true untuk konfirmasi eksekusi.');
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

    /** Folder paket terpasang: satu direktori yang memuat backend, frontend, dan daemon. */
    private function packageDir(array $item): string
    {
        $root = $item['type'] === 'widget' ? 'widgets' : 'plugins';

        return base_path("{$root}/{$item['backend']}");
    }
}
