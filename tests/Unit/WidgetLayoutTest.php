<?php

namespace Tests\Unit;

use App\Models\Setting;
use App\Support\WidgetLayout;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\TestCase;

class WidgetLayoutTest extends TestCase
{
    use RefreshDatabase;

    /**
     * Ambil grid default surface dari manifest.json asli (bukan hardcode) — nilai
     * colSpan/rowSpan widget di repo ini bisa berubah kapan saja (bukan fixture
     * yang dikunci test), jadi expected value harus ikut sumber yang sama dgn resolveAll().
     */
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

    public function test_widget_yang_belum_pernah_digeser_dapat_default_penuh(): void
    {
        $grid = $this->manifestGrid('ai-chat', 'panel');
        $layout = WidgetLayout::resolveAll();

        $this->assertSame(
            ['col' => 7, 'row' => 7, 'colSpan' => $grid['colSpan'], 'rowSpan' => $grid['rowSpan'], 'title' => 'Panel', 'kind' => 'overlay'],
            $layout['ai-chat:panel'],
        );
    }

    public function test_override_tersimpan_digabung_dengan_default_colspan_manifest(): void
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

    public function test_surface_kind_window_dikecualikan(): void
    {
        $layout = WidgetLayout::resolveAll();

        $this->assertArrayNotHasKey('metrics:system-monitor', $layout);
    }

    public function test_konstanta_grid_sinkron_dengan_frontend(): void
    {
        $this->assertSame(24, WidgetLayout::GRID_COLS);
        $this->assertSame(14, WidgetLayout::GRID_ROWS);
    }
}
