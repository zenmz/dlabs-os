<?php

namespace Tests\Unit;

use App\Models\Setting;
use App\Support\WidgetLayout;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\TestCase;

class WidgetLayoutTest extends TestCase
{
    use RefreshDatabase;

    // Reads the default surface grid from the real manifest.json (not hardcoded): widget colSpan/rowSpan may change, so expectations must follow the same source as resolveAll().
    private function manifestGrid(string $slug, string $surfaceId): array
    {
        foreach (glob(base_path('widgets/*/manifest.json')) as $path) {
            $manifest = json_decode(file_get_contents($path), true);

            if (($manifest['slug'] ?? null) !== $slug) {
                continue;
            }

            return collect($manifest['surfaces'])->firstWhere('id', $surfaceId)['grid'];
        }

        $this->fail("Widget \"{$slug}\" tak ditemukan di widgets/*/manifest.json.");
    }

    public function test_widget_never_moved_gets_full_default(): void
    {
        $grid = $this->manifestGrid('ai-chat', 'panel');
        $layout = WidgetLayout::resolveAll();

        $this->assertSame(
            ['col' => 7, 'row' => 7, 'colSpan' => $grid['colSpan'], 'rowSpan' => $grid['rowSpan'], 'title' => 'Panel', 'kind' => 'overlay'],
            $layout['ai-chat:panel'],
        );
    }

    public function test_stored_override_merges_with_manifest_default_colspan(): void
    {
        $grid = $this->manifestGrid('metrics', 'cpu');

        Setting::create(['key' => WidgetLayout::SETTING_KEY, 'value' => [
            'metrics:cpu' => ['col' => 17, 'row' => 1],
        ]]);

        $layout = WidgetLayout::resolveAll();

        $this->assertSame(
            ['col' => 17, 'row' => 1, 'colSpan' => $grid['colSpan'], 'rowSpan' => $grid['rowSpan'], 'title' => 'Cpu', 'kind' => 'rail'],
            $layout['metrics:cpu'],
        );
    }

    public function test_surface_kind_window_is_excluded(): void
    {
        $layout = WidgetLayout::resolveAll();

        $this->assertArrayNotHasKey('metrics:system-monitor', $layout);
    }

    public function test_grid_constants_are_in_sync_with_frontend(): void
    {
        $this->assertSame(24, WidgetLayout::GRID_COLS);
        $this->assertSame(14, WidgetLayout::GRID_ROWS);
    }
}
