<?php

namespace App\Widgets\AiChat\Tests\Unit;

use App\Widgets\AiChat\Support\DesktopAsciiRenderer;
use Tests\TestCase;

class DesktopAsciiRendererTest extends TestCase
{
    public function test_single_window_is_drawn_as_a_box(): void
    {
        $diagram = DesktopAsciiRenderer::render(
            [['title' => 'Metrics', 'x' => 0, 'y' => 0, 'width' => 400, 'height' => 200, 'zIndex' => 1, 'minimized' => false]],
            ['width' => 800, 'height' => 400],
        );

        $lines = explode("\n", $diagram);
        $this->assertStringStartsWith('┌', $lines[0]);
        $this->assertStringContainsString('Metrics', $lines[0]);
    }

    public function test_higher_z_window_overwrites_overlap(): void
    {
        $diagram = DesktopAsciiRenderer::render(
            [
                ['title' => 'Back', 'x' => 0, 'y' => 0, 'width' => 400, 'height' => 400, 'zIndex' => 1, 'minimized' => false],
                ['title' => 'Front', 'x' => 100, 'y' => 100, 'width' => 400, 'height' => 400, 'zIndex' => 2, 'minimized' => false],
            ],
            ['width' => 800, 'height' => 800],
        );

        $this->assertStringContainsString('Front', $diagram);
    }

    public function test_minimized_window_is_excluded_from_diagram(): void
    {
        $diagram = DesktopAsciiRenderer::render(
            [['title' => 'Hidden', 'x' => 0, 'y' => 0, 'width' => 400, 'height' => 200, 'zIndex' => 1, 'minimized' => true]],
            ['width' => 800, 'height' => 400],
        );

        $this->assertSame('', $diagram);
    }

    public function test_empty_window_list_yields_empty_string(): void
    {
        $this->assertSame('', DesktopAsciiRenderer::render([], ['width' => 800, 'height' => 400]));
    }

    public function test_render_full_includes_widgets_on_the_same_canvas(): void
    {
        $diagram = DesktopAsciiRenderer::renderFull(
            [],
            ['metrics:cpu' => ['title' => 'CPU', 'col' => 18, 'row' => 0, 'colSpan' => 6, 'rowSpan' => 2]],
            ['cols' => 24, 'rows' => 14],
        );

        $this->assertStringContainsString('CPU', $diagram);
    }

    public function test_render_full_window_overwrites_overlapping_widget(): void
    {
        $diagram = DesktopAsciiRenderer::renderFull(
            [['title' => 'DWebEnv', 'x' => 0, 'y' => 0, 'width' => 800, 'height' => 400, 'zIndex' => 9, 'minimized' => false]],
            ['ai-chat:panel' => ['title' => 'AiChat', 'col' => 0, 'row' => 0, 'colSpan' => 24, 'rowSpan' => 14]],
            ['cols' => 24, 'rows' => 14],
            ['width' => 800, 'height' => 400],
        );

        $this->assertStringContainsString('DWebEnv', $diagram);
        $this->assertStringNotContainsString('AiChat', $diagram);
    }

    public function test_render_full_widget_still_shown_without_windows(): void
    {
        $diagram = DesktopAsciiRenderer::renderFull(
            [],
            ['greeting:greeting' => ['title' => 'Greeting', 'col' => 8, 'row' => 0, 'colSpan' => 7, 'rowSpan' => 5]],
            ['cols' => 24, 'rows' => 14],
        );

        $this->assertNotSame('', $diagram);
        $this->assertStringContainsString('Greeting', $diagram);
    }

    public function test_render_full_adjacent_widgets_do_not_overwrite_borders(): void
    {
        // Touching widgets must keep two separate border rows instead of rounding onto one.
        $diagram = DesktopAsciiRenderer::renderFull(
            [],
            [
                'a' => ['title' => 'A', 'col' => 0, 'row' => 0, 'colSpan' => 4, 'rowSpan' => 2],
                'b' => ['title' => 'B', 'col' => 0, 'row' => 2, 'colSpan' => 4, 'rowSpan' => 2],
            ],
            ['cols' => 4, 'rows' => 4],
            null,
            4,
            4,
        );

        $lines = explode("\n", $diagram);
        $this->assertStringStartsWith('└', $lines[1]);
        $this->assertStringStartsWith('┌', $lines[2]);
    }

    public function test_window_at_right_canvas_edge_stays_in_bounds(): void
    {
        // x=780,width=20 on an 800×400 viewport: left clamps to gridWidth-1; rows must stay 60 chars.
        $diagram = DesktopAsciiRenderer::render(
            [['title' => 'Edge', 'x' => 780, 'y' => 0, 'width' => 20, 'height' => 200, 'zIndex' => 1, 'minimized' => false]],
            ['width' => 800, 'height' => 400],
        );

        foreach (explode("\n", $diagram) as $line) {
            $this->assertLessThanOrEqual(60, mb_strlen($line));
        }
    }

    public function test_window_at_bottom_canvas_edge_stays_in_bounds(): void
    {
        // y=380,height=20 on an 800×400 viewport: top clamps to gridHeight-1; no row beyond the 20 declared.
        $diagram = DesktopAsciiRenderer::render(
            [['title' => 'Edge', 'x' => 0, 'y' => 380, 'width' => 100, 'height' => 20, 'zIndex' => 1, 'minimized' => false]],
            ['width' => 800, 'height' => 400],
        );

        $this->assertLessThanOrEqual(20, count(explode("\n", $diagram)));
    }
}
