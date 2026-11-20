<?php

namespace App\Widgets\AiChat\Mcp\Tools;

use App\AgentMesh\Answering\UntrustedText;
use App\AgentMesh\Policy\Defaults;
use App\Models\Project;
use App\Models\Setting;
use App\Support\PluginManager;
use App\Support\WidgetLayout;
use App\Support\WindowLayout;
use App\Widgets\AiChat\Support\DesktopAsciiRenderer;
use Laravel\Mcp\Request;
use Laravel\Mcp\Response;
use Laravel\Mcp\Server\Tool;
use Laravel\Mcp\Server\Tools\Annotations\IsReadOnly;

/** Live desktop state read server-side, so it works without recent chat activity; one tool for windows and widgets alike. */
#[IsReadOnly]
class GetDesktopContextTool extends Tool
{
    protected string $name = 'get_desktop_context';

    protected string $description = 'Get the current DLabsOS desktop context: installed plugins, projects, open windows (plugin/widget) with position/size, the rail/overlay widget grid layout (Metrics cards, ai-chat panel, greeting, etc.), and 3 ASCII layout diagrams (`diagrams.windows` for windows/plugins only, `diagrams.widgets` for rail/overlay widgets only, `diagrams.full` combining windows + widgets + not-yet-opened plugins in the dock). Call when the user mentions "desktop", "project", "window", "widget", "plugin", "position"/"layout", or when you need the workspace state to answer accurately.';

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
        $names = array_column($pluginList, 'name', 'slug');
        // plugins set window titles from their content (a contact's nickname, a shared document); a custom title can be member-written
        foreach ($browser['windows'] ?? [] as $window) {
            if ($window['title'] !== '' && isset($names[$window['app']]) && $window['title'] !== UntrustedText::line((string) $names[$window['app']])) {
                Defaults::taint()->markTainted();
                break;
            }
        }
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

    /** Windows (plugin or widget) come from the server-side `window_layout` Setting. */
    private function buildBrowserContext(): array
    {
        $stored = Setting::where('key', WindowLayout::SETTING_KEY)->value('value') ?? [];

        $windows = collect($stored['windows'] ?? [])
            ->map(fn ($w) => [
                'title' => UntrustedText::line((string) ($w['title'] ?? '')),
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

    /** Dock is a text list, not positioned boxes: MCP returns no dock position data, so none is invented. */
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
                $full .= "\n[dock, not opened: {$dockOnly->implode(', ')}]";
            }
        }

        return array_filter([
            'windows' => DesktopAsciiRenderer::render($windows, $viewport) ?: null,
            'widgets' => DesktopAsciiRenderer::renderFull([], $widgetLayout, $gridDims) ?: null,
            'full' => $full ?: null,
        ], fn ($v) => $v !== null);
    }
}
