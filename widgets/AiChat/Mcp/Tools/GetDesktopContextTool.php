<?php

namespace App\Widgets\AiChat\Mcp\Tools;

use App\Models\Project;
use App\Models\Setting;
use App\Support\PluginManager;
use App\Support\WidgetLayout;
use App\Support\WindowLayout;
use App\Widgets\AiChat\Support\DesktopAsciiRenderer;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;

/**
 * Keadaan desktop DLabsOS user SEKARANG: plugin terpasang, project, window (plugin/widget)
 * yang sedang terbuka, dan layout grid widget rail/overlay (kartu Metrics, panel ai-chat, dll).
 * Semuanya dibaca live dari server (Setting) — window TIDAK lagi bergantung snapshot yang
 * menumpang pesan chat, jadi tool ini bisa dipanggil kapan saja tanpa perlu aktivitas chat
 * baru-baru ini. Satu-satunya tool "keadaan desktop" — sengaja tak dipecah jadi tool terpisah
 * per jenis surface (window vs widget) supaya asisten tak perlu tahu dua tool berbeda utk satu
 * pertanyaan yang sama secara konsep. Dipanggil on-demand oleh asisten (tak membebani prompt
 * tiap turn).
 */
class GetDesktopContextTool extends Tool
{
    protected string $name = 'get_desktop_context';

    protected string $description = 'Ambil konteks desktop DLabsOS user saat ini: plugin terpasang, project, window (plugin/widget) yang sedang terbuka (posisi/ukuran), layout grid widget rail/overlay (posisi kartu Metrics, panel ai-chat, greeting, dll), dan 3 diagram ASCII tata letak (`diagrams.windows` khusus window/plugin, `diagrams.widgets` khusus widget rail/overlay, `diagrams.full` gabungan window+widget+dock plugin belum dibuka). Panggil saat user menyinggung "desktop", "project", "window", "widget", "plugin", "posisi"/"tata letak", atau saat kamu butuh tahu keadaan workspace-nya untuk menjawab tepat.';

    public function handle(Request $request, PluginManager $plugins): Response
    {
        $pluginList = collect($plugins->all())
            ->map(fn ($m) => [
                'slug' => $m['slug'] ?? '',
                'name' => $m['name'] ?? ($m['slug'] ?? ''),
                'description' => $m['description'] ?? '',
            ])
            ->values()
            ->all();

        $browser = $this->buildBrowserContext();
        $widgetsData = [
            'grid' => ['cols' => WidgetLayout::GRID_COLS, 'rows' => WidgetLayout::GRID_ROWS],
            'layout' => WidgetLayout::resolveAll(),
        ];

        $context = [
            'plugins' => $pluginList,
            'projects' => Project::query()
                ->orderBy('name')
                ->limit(50)
                ->get(['name', 'path'])
                ->map(fn (Project $p) => array_filter([
                    'name' => $p->name,
                    'path' => $p->path,
                    'domain' => $p->domain,
                ], fn ($v) => $v !== null && $v !== ''))
                ->all(),
            'browser' => $browser,
            'widgets' => $widgetsData,
            'diagrams' => $this->buildDiagrams($browser, $widgetsData, $pluginList),
        ];

        return Response::json(array_filter($context, fn ($v) => $v !== null && $v !== []));
    }

    /**
     * Window (dibuka plugin ATAU widget) dibaca langsung dari Setting
     * `window_layout` — sumber kebenaran server-side, tak lagi bergantung
     * snapshot yang menumpang pesan chat (lihat WindowLayout, windowStore.js).
     */
    private function buildBrowserContext(): array
    {
        $stored = Setting::where('key', WindowLayout::SETTING_KEY)->value('value') ?? [];

        $windows = collect($stored['windows'] ?? [])
            ->map(fn ($w) => [
                'title' => $w['title'] ?? '',
                'app' => $w['pluginSlug'] ?? '',
                'x' => $w['x'] ?? 0,
                'y' => $w['y'] ?? 0,
                'width' => $w['width'] ?? 0,
                'height' => $w['height'] ?? 0,
                'zIndex' => $w['zIndex'] ?? 0,
                'minimized' => (bool) ($w['minimized'] ?? false),
            ])
            ->all();

        if ($windows === []) {
            return [];
        }

        $active = collect($windows)->reject(fn ($w) => $w['minimized'])->sortByDesc('zIndex')->first();

        return array_filter([
            'windows' => $windows,
            'activeWindow' => $active['title'] ?? null,
            'viewport' => $stored['viewport'] ?? null,
        ], fn ($v) => $v !== null);
    }

    /**
     * 3 diagram ASCII terpisah, tiap satu jawab pertanyaan spasial yang beda:
     * - `windows` — cuma window (plugin) yang terbuka, murni piksel, gampang dibaca
     *   kalau pertanyaannya soal tumpang-tindih window saja.
     * - `widgets` — cuma widget rail/overlay (grid), lepas dari window supaya bentuk
     *   asli tata letak grid-nya kelihatan tanpa ketutup window.
     * - `full` — gabungan window+widget di satu kanvas yang sama (lihat
     *   DesktopAsciiRenderer::renderFull, widget selalu di layer bawah window),
     *   ditutup baris dock: plugin terpasang yang BELUM punya window terbuka.
     *   Dock cuma daftar teks (bukan kotak berposisi) karena tak ada data posisi
     *   dock/taskbar yang dikembalikan MCP — jangan mengarang koordinatnya.
     */
    private function buildDiagrams(array $browser, array $widgetsData, array $pluginList): array
    {
        $windows = $browser['windows'] ?? [];
        $viewport = $browser['viewport'] ?? null;
        $widgetLayout = $widgetsData['layout'] ?? [];
        $gridDims = $widgetsData['grid'] ?? null;

        $full = DesktopAsciiRenderer::renderFull($windows, $widgetLayout, $gridDims, $viewport);
        if ($full !== '') {
            $openSlugs = collect($windows)->pluck('app')->filter()->unique();
            $dockOnly = collect($pluginList)->pluck('slug')->filter()->diff($openSlugs)->values();
            if ($dockOnly->isNotEmpty()) {
                $full .= "\n[dock, belum dibuka: {$dockOnly->implode(', ')}]";
            }
        }

        return array_filter([
            'windows' => DesktopAsciiRenderer::render($windows, $viewport) ?: null,
            'widgets' => DesktopAsciiRenderer::renderFull([], $widgetLayout, $gridDims) ?: null,
            'full' => $full ?: null,
        ], fn ($v) => $v !== null);
    }
}
