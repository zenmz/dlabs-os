<?php

namespace App\Plugins\DSystem\Http\Controllers;

use App\Http\Controllers\Controller;
use App\Jobs\RebuildAssetsJob;
use App\Plugins\DSystem\Support\DSystemInventory;
use App\Support\McpToggleStore;
use App\Support\McpToolRegistry;
use App\Support\PluginPackager;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;
use Illuminate\Support\Facades\Artisan;
use Illuminate\Support\Facades\Cache;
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
            return response()->json(['message' => $e->getMessage()], 422);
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
            return response()->json(['message' => "{$data['type']} \"{$data['slug']}\" tidak terpasang."], 404);
        }

        if (! $item['removable']) {
            return response()->json(['message' => 'DSystem tidak bisa mencopot dirinya sendiri.'], 422);
        }

        $packageDir = $this->packageDir($item);

        // Rollback migrasi HARUS sebelum remove() — file down() ikut terhapus.
        if (($data['purge'] ?? false) && $item['hasMigrations']) {
            $rel = str_replace(base_path().DIRECTORY_SEPARATOR, '', $packageDir.'/database/migrations');

            try {
                Artisan::call('migrate:reset', ['--path' => $rel, '--force' => true]);
            } catch (Throwable $e) {
                return response()->json(['message' => 'Gagal rollback migrasi: '.$e->getMessage()], 500);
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
            throw new RuntimeException('Tidak bisa membuka file zip.');
        }

        $json = $zip->getFromName('manifest.json');
        $zip->close();

        if ($json === false) {
            throw new RuntimeException('manifest.json tidak ditemukan di dalam zip — bukan paket yang valid.');
        }

        $manifest = json_decode($json, true);

        if (! is_array($manifest)) {
            throw new RuntimeException('manifest.json tidak valid.');
        }

        // Widget punya daftar surface; plugin tidak.
        return ! empty($manifest['surfaces']) ? 'widget' : 'plugin';
    }

    private function queueRebuild(string $action): void
    {
        RebuildAssetsJob::enqueue($action);
    }
}
