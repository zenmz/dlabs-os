<?php

namespace App\Plugins\DSystem\Http\Controllers;

use App\Http\Controllers\Controller;
use App\Jobs\RebuildAssetsJob;
use App\Plugins\DSystem\Support\DSystemInventory;
use App\Support\ApiMessage;
use App\Support\McpToggleStore;
use App\Support\McpToolRegistry;
use App\Support\PluginPackager;
use App\Support\Updater\Updater;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;
use Illuminate\Support\Facades\Artisan;
use Illuminate\Support\Facades\Cache;
use Illuminate\Support\Facades\Process;
use RuntimeException;
use Throwable;
use ZipArchive;

class DSystemController extends Controller
{
    public function items(DSystemInventory $inventory): JsonResponse
    {
        return response()->json($inventory->all());
    }

    /**
     * Install widget/plugin dari .zip yang di-upload. Tipe di-auto-deteksi dari manifest
     * di dalam zip (punya `surfaces[]` → widget; selain itu → plugin).
     */
    public function install(Request $request, PluginPackager $packager): JsonResponse
    {
        $request->validate([
            'package' => ['required', 'file', 'mimetypes:application/zip,application/octet-stream'],
        ]);

        $zipPath = $request->file('package')->getRealPath();

        try {
            $type = $this->detectType($zipPath);

            $kernelVersion = config('workspace.kernel_version');

            if ($type === 'widget') {
                $result = $packager->import($zipPath, base_path('widgets'), force: true, requireBackend: false, kernelVersion: $kernelVersion);
            } else {
                $result = $packager->import($zipPath, base_path('plugins'), force: true, requireBackend: true, kernelVersion: $kernelVersion);
            }
        } catch (RuntimeException $e) {
            return ApiMessage::error($e->getMessage());
        }

        $this->queueRebuild("install {$type}:{$result['slug']}");

        return response()->json([
            'ok' => true,
            'type' => $type,
            'slug' => $result['slug'],
            'name' => $result['name'],
        ]);
    }

    /**
     * Copot widget/plugin. Default hapus-file-saja (aman); `purge=true` sekalian
     * rollback migrasi (drop tabel) SEBELUM file dihapus (butuh file down()).
     */
    public function uninstall(Request $request, DSystemInventory $inventory, PluginPackager $packager): JsonResponse
    {
        $data = $request->validate([
            'type' => ['required', 'in:widget,plugin'],
            'slug' => ['required', 'string'],
            'purge' => ['sometimes', 'boolean'],
        ]);

        $item = $inventory->find($data['type'], $data['slug']);

        if (! $item) {
            return ApiMessage::error('dsystem::errors.item_not_installed', ['type' => $data['type'], 'slug' => $data['slug']], 404);
        }

        if (! $item['removable']) {
            return ApiMessage::error('dsystem::errors.cannot_uninstall_self');
        }

        $packageDir = $this->packageDir($item);

        // Rollback migrasi HARUS sebelum remove() — file down() ikut terhapus.
        if (($data['purge'] ?? false) && $item['hasMigrations']) {
            $rel = str_replace(base_path().DIRECTORY_SEPARATOR, '', $packageDir.'/database/migrations');

            try {
                Artisan::call('migrate:reset', ['--path' => $rel, '--force' => true]);
            } catch (Throwable $e) {
                return ApiMessage::error('dsystem::errors.migration_rollback_failed', ['error' => $e->getMessage()], 500);
            }
        }

        $packager->remove($packageDir);

        $this->queueRebuild("uninstall {$item['type']}:{$item['slug']}");

        return response()->json(['ok' => true, 'type' => $item['type'], 'slug' => $item['slug']]);
    }

    public function rebuildStatus(): JsonResponse
    {
        return response()->json(Cache::get(RebuildAssetsJob::CACHE_KEY, ['state' => 'idle']));
    }

    /**
     * Keadaan pembaruan node. Logikanya milik core (`App\Support\Updater`) — DSystem cuma
     * permukaannya, jadi mencopot paket ini menghilangkan layarnya, bukan pembaruannya.
     */
    public function updates(Updater $updater): JsonResponse
    {
        // TANPA menjangkau jaringan: dijawab dari ref remote yang sudah ada di disk.
        // Memeriksa ulang ke remote di sini berarti satu permintaan HTTP menahan worker
        // Octane lebih dari semenit di instalasi dengan dua puluhan repo.
        return response()->json([
            'repos' => $updater->check(fetch: false),
            'last_run' => $updater->lastRun(),
        ]);
    }

    /** Periksa ke remote — lambat dengan sendirinya, jadi selalu dari aksi yang diminta orang. */
    public function updatesCheck(Updater $updater): JsonResponse
    {
        return response()->json([
            'repos' => $updater->check(),
            'last_run' => $updater->lastRun(),
        ]);
    }

    /**
     * Terapkan sekarang, tanpa menunggu unit terjadwal. Dijalankan sebagai proses terpisah
     * dengan alasan yang sama dengan `update:apply` memanggil `update:rebuild` terpisah:
     * pohon kode yang barusan bergerak tak boleh dilanjutkan proses yang memuatnya sebelum
     * bergerak — di sini proses itu adalah worker Octane yang melayani permintaan ini.
     */
    public function updatesApply(): JsonResponse
    {
        $result = Process::path(base_path())
            ->timeout((int) config('dsystem.rebuild_timeout', 600))
            ->run('php artisan update:apply');

        return response()->json([
            'ok' => $result->successful(),
            'output' => trim($result->errorOutput() ?: $result->output()),
        ]);
    }

    public function mcpTools(McpToolRegistry $registry, McpToggleStore $toggles): JsonResponse
    {
        $state = $toggles->state();

        $tools = collect($registry->toolClasses())
            ->map(function (string $class) use ($state) {
                $tool = app($class);

                return [
                    'name' => $tool->name(),
                    'title' => $tool->title(),
                    'description' => $tool->description(),
                    'group' => $this->groupFor($class),
                    'enabled' => ! in_array($tool->name(), $state['disabled'], true),
                ];
            })
            ->sortBy(['group', 'name'])
            ->values();

        return response()->json([
            'globalEnabled' => $state['enabled'],
            'tools' => $tools,
        ]);
    }

    public function mcpUpdate(Request $request, McpToggleStore $toggles): JsonResponse
    {
        $data = $request->validate([
            'globalEnabled' => ['sometimes', 'boolean'],
            'tool' => ['sometimes', 'string'],
            'enabled' => ['sometimes', 'boolean'],
        ]);

        if (array_key_exists('globalEnabled', $data)) {
            $toggles->setGlobalEnabled($data['globalEnabled']);
        }

        if (array_key_exists('tool', $data) && array_key_exists('enabled', $data)) {
            $toggles->setToolEnabled($data['tool'], $data['enabled']);
        }

        return $this->mcpTools(app(McpToolRegistry::class), $toggles);
    }

    /** Kelompok tampilan berdasarkan segmen namespace kelas tool (App\Plugins\{X}\..., App\Widgets\{X}\...). */
    private function groupFor(string $class): string
    {
        if (preg_match('/^App\\\\(?:Plugins|Widgets)\\\\(\w+)\\\\/', $class, $m)) {
            return $m[1];
        }

        return 'core';
    }

    /** Folder paket terpasang: satu direktori yang memuat backend, frontend, dan daemon. */
    private function packageDir(array $item): string
    {
        $root = $item['type'] === 'widget' ? 'widgets' : 'plugins';

        return base_path("{$root}/{$item['backend']}");
    }

    /** Baca manifest.json dari dalam zip untuk menentukan widget vs plugin. */
    private function detectType(string $zipPath): string
    {
        $zip = new ZipArchive;

        if ($zip->open($zipPath) !== true) {
            throw new RuntimeException('dsystem::errors.zip_unreadable');
        }

        $json = $zip->getFromName('manifest.json');
        $zip->close();

        if ($json === false) {
            throw new RuntimeException('dsystem::errors.manifest_missing');
        }

        $manifest = json_decode($json, true);

        if (! is_array($manifest)) {
            throw new RuntimeException('dsystem::errors.manifest_invalid');
        }

        // Widget punya daftar surface; plugin tidak.
        return ! empty($manifest['surfaces']) ? 'widget' : 'plugin';
    }

    private function queueRebuild(string $action): void
    {
        RebuildAssetsJob::enqueue($action);
    }
}
