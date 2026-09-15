<?php

namespace App\Widgets\AiChat\Tests\Unit;

use App\Widgets\AiChat\Support\DesktopAsciiRenderer;
use Tests\TestCase;

class DesktopAsciiRendererTest extends TestCase
{
    public function test_window_tunggal_digambar_sebagai_kotak(): void
    {
        $diagram = DesktopAsciiRenderer::render(
            [['title' => 'Metrics', 'x' => 0, 'y' => 0, 'width' => 400, 'height' => 200, 'zIndex' => 1, 'minimized' => false]],
            ['width' => 800, 'height' => 400],
        );

        $lines = explode("\n", $diagram);
        $this->assertStringStartsWith('┌', $lines[0]);
        $this->assertStringContainsString('Metrics', $lines[0]);
    }

    public function test_window_z_lebih_tinggi_menimpa_area_overlap(): void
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

    public function test_window_minimized_dikecualikan_dari_diagram(): void
    {
        $diagram = DesktopAsciiRenderer::render(
            [['title' => 'Hidden', 'x' => 0, 'y' => 0, 'width' => 400, 'height' => 200, 'zIndex' => 1, 'minimized' => true]],
            ['width' => 800, 'height' => 400],
        );

        $this->assertSame('', $diagram);
    }

    public function test_daftar_window_kosong_menghasilkan_string_kosong(): void
    {
        $this->assertSame('', DesktopAsciiRenderer::render([], ['width' => 800, 'height' => 400]));
    }

    public function test_render_full_menyertakan_widget_di_kanvas_yang_sama(): void
    {
        $diagram = DesktopAsciiRenderer::renderFull(
            [],
            ['metrics:cpu' => ['title' => 'CPU', 'col' => 18, 'row' => 0, 'colSpan' => 6, 'rowSpan' => 2]],
            ['cols' => 24, 'rows' => 14],
        );

        $this->assertStringContainsString('CPU', $diagram);
    }

    public function test_render_full_window_menimpa_widget_yang_tumpang_tindih(): void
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

    public function test_render_full_widget_tetap_tampil_kalau_tak_ada_window(): void
    {
        $diagram = DesktopAsciiRenderer::renderFull(
            [],
            ['greeting:greeting' => ['title' => 'Greeting', 'col' => 8, 'row' => 0, 'colSpan' => 7, 'rowSpan' => 5]],
            ['cols' => 24, 'rows' => 14],
        );

        $this->assertNotSame('', $diagram);
        $this->assertStringContainsString('Greeting', $diagram);
    }

    public function test_render_full_widget_bersebelahan_tak_saling_menimpa_border(): void
    {
        // Dua widget yang row-nya persis nempel (A berakhir di row2, B mulai di row2) —
        // border bawah A dan border atas B harus tetap dua baris terpisah, bukan
        // dibulatkan ke baris yang sama lalu saling menimpa (bug: kelihatan numpuk
        // padahal cuma bersebelahan).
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

    public function test_window_menempel_tepi_kanan_kanvas_tak_keluar_batas(): void
    {
        // x=780,width=20 pada viewport 800×400, kanvas default 60×20 → left ke-clamp
        // persis di gridWidth-1 (59). Bug lama: clamp($candidate, $left+1, $gridWidth-1)
        // dipanggil dgn min(60) > max(59), hasilnya $right melebihi indeks kanvas yang
        // valid (baris jadi 61 karakter, bukan 60).
        $diagram = DesktopAsciiRenderer::render(
            [['title' => 'Edge', 'x' => 780, 'y' => 0, 'width' => 20, 'height' => 200, 'zIndex' => 1, 'minimized' => false]],
            ['width' => 800, 'height' => 400],
        );

        foreach (explode("\n", $diagram) as $line) {
            $this->assertLessThanOrEqual(60, mb_strlen($line));
        }
    }

    public function test_window_menempel_tepi_bawah_kanvas_tak_keluar_batas(): void
    {
        // y=380,height=20 pada viewport 800×400, kanvas default 60×20 → top ke-clamp
        // persis di gridHeight-1 (19). Bug lama menghasilkan baris ke-21 (bogus,
        // di luar kanvas 20 baris yang dideklarasikan).
        $diagram = DesktopAsciiRenderer::render(
            [['title' => 'Edge', 'x' => 0, 'y' => 380, 'width' => 100, 'height' => 20, 'zIndex' => 1, 'minimized' => false]],
            ['width' => 800, 'height' => 400],
        );

        $this->assertLessThanOrEqual(20, count(explode("\n", $diagram)));
    }
}
