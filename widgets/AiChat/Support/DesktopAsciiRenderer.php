<?php

namespace App\Widgets\AiChat\Support;

/**
 * Render daftar window (posisi/ukuran pixel) jadi diagram kotak ASCII skala-turun,
 * supaya asisten AI bisa "melihat" tata letak sekilas tanpa mental-math dari koordinat.
 * Dipanggil GetDesktopContextTool, bukan bagian kontrak publik lain.
 */
class DesktopAsciiRenderer
{
    public static function render(array $windows, ?array $viewport = null, int $gridWidth = 60, int $gridHeight = 20): string
    {
        return self::renderFull($windows, [], null, $viewport, $gridWidth, $gridHeight);
    }

    /**
     * Sama seperti render(), tapi menyertakan widget rail/overlay (grid col/row) di
     * kanvas yang sama — dikonversi ke ruang piksel yang sama dgn window (grid →
     * fraksi viewport) supaya bisa dibandingkan langsung. Widget SELALU digambar di
     * bawah window (layer desktop, zIndex sentinel di bawah window manapun) karena
     * window adalah app aktif yang menutupi permukaan desktop di baliknya.
     *
     * @param  array  $widgets  map/list entry {title?, col, row, colSpan, rowSpan}
     * @param  array|null  $gridDims  {cols, rows} dimensi grid widget (WidgetLayout::GRID_*)
     */
    public static function renderFull(array $windows, array $widgets = [], ?array $gridDims = null, ?array $viewport = null, int $gridWidth = 60, int $gridHeight = 20): string
    {
        $visibleWindows = array_values(array_filter($windows, fn ($w) => empty($w['minimized'])));

        [$viewportWidth, $viewportHeight] = self::resolveViewport($visibleWindows, $viewport, $gridDims);

        $widgetBoxes = [];
        if ($widgets !== [] && $gridDims) {
            $cols = max(1, (int) ($gridDims['cols'] ?? 24));
            $rows = max(1, (int) ($gridDims['rows'] ?? 14));

            foreach ($widgets as $key => $widget) {
                $widgetBoxes[] = [
                    'title' => (string) ($widget['title'] ?? $key),
                    'x' => ($widget['col'] ?? 0) / $cols * $viewportWidth,
                    'y' => ($widget['row'] ?? 0) / $rows * $viewportHeight,
                    'width' => max(1, (int) ($widget['colSpan'] ?? 1)) / $cols * $viewportWidth,
                    'height' => max(1, (int) ($widget['rowSpan'] ?? 1)) / $rows * $viewportHeight,
                    'zIndex' => -1,
                    'minimized' => false,
                ];
            }
        }

        $all = array_merge($widgetBoxes, $visibleWindows);
        if ($all === []) {
            return '';
        }

        $canvas = array_fill(0, $gridHeight, array_fill(0, $gridWidth, ' '));

        // Urutan gambar = urutan stack asli (z rendah dulu) supaya window/widget z lebih
        // tinggi menimpa cell overlap-nya, meniru window opaque yang menutupi.
        usort($all, fn ($a, $b) => ($a['zIndex'] ?? 0) <=> ($b['zIndex'] ?? 0));

        foreach ($all as $item) {
            $canvas = self::drawWindow($canvas, $item, $viewportWidth, $viewportHeight, $gridWidth, $gridHeight);
        }

        return implode("\n", array_map(fn ($row) => rtrim(implode('', $row)), $canvas));
    }

    private static function resolveViewport(array $windows, ?array $viewport, ?array $gridDims = null): array
    {
        $width = $viewport['width'] ?? null;
        $height = $viewport['height'] ?? null;
        if ($width && $height) {
            return [(float) $width, (float) $height];
        }

        // Tak ada window terbuka (jadi tak ada viewport tersimpan) tapi ada widget mau
        // digambar — pakai dimensi grid widget itu sendiri sbg "viewport" virtual supaya
        // posisi widget tak terdistorsi (skala 1:1, bukan dibagi 0/1).
        if ($windows === [] && $gridDims) {
            return [(float) max(1, $gridDims['cols'] ?? 24), (float) max(1, $gridDims['rows'] ?? 14)];
        }

        // Viewport tak dikirim (mis. data lama) — fallback ke bounding box window itu
        // sendiri supaya diagram tetap proporsional relatif satu sama lain.
        $maxX = 0;
        $maxY = 0;
        foreach ($windows as $window) {
            $maxX = max($maxX, ($window['x'] ?? 0) + ($window['width'] ?? 0));
            $maxY = max($maxY, ($window['y'] ?? 0) + ($window['height'] ?? 0));
        }

        return [max($maxX, 1), max($maxY, 1)];
    }

    private static function drawWindow(array $canvas, array $window, float $viewportWidth, float $viewportHeight, int $gridWidth, int $gridHeight): array
    {
        $scaleX = $gridWidth / $viewportWidth;
        $scaleY = $gridHeight / $viewportHeight;

        $x = $window['x'] ?? 0;
        $y = $window['y'] ?? 0;

        $left = self::clamp((int) round($x * $scaleX), 0, $gridWidth - 1);
        $top = self::clamp((int) round($y * $scaleY), 0, $gridHeight - 1);

        // Kanan/bawah dihitung dari posisi UJUNG absolut (x+width, y+height), bukan
        // left+round(width) — supaya dua rect yang bersebelahan persis (mis. widget grid
        // yang row-nya nempel, row cell A berakhir persis di row cell B mulai) tak pernah
        // dibulatkan ke baris/kolom yang sama secara independen dan saling menimpa border,
        // seolah numpuk padahal cuma nempel.
        $right = self::clamp((int) round(($x + ($window['width'] ?? 0)) * $scaleX) - 1, 0, $gridWidth - 1);
        $bottom = self::clamp((int) round(($y + ($window['height'] ?? 0)) * $scaleY) - 1, 0, $gridHeight - 1);

        // Kalau window/widget menempel persis di kolom/baris TERAKHIR kanvas, $left/$top
        // sudah di-clamp ke gridWidth-1/gridHeight-1 duluan — geser left/top mundur (bukan
        // paksa right/bottom ke depan) supaya kotak tak pernah keluar indeks array kanvas
        // yang valid (dulu clamp($candidate, $left+1, $gridWidth-1) bisa dipanggil dgn
        // min > max saat $left == $gridWidth-1, hasilnya $right melebihi $gridWidth-1).
        if ($right <= $left) {
            $left = max(0, $right - 1);
            $right = min($gridWidth - 1, $left + 1);
        }
        if ($bottom <= $top) {
            $top = max(0, $bottom - 1);
            $bottom = min($gridHeight - 1, $top + 1);
        }

        for ($row = $top; $row <= $bottom; $row++) {
            for ($col = $left; $col <= $right; $col++) {
                $isTopOrBottom = $row === $top || $row === $bottom;
                $isLeftOrRight = $col === $left || $col === $right;

                $canvas[$row][$col] = match (true) {
                    $isTopOrBottom && $isLeftOrRight => match (true) {
                        $row === $top && $col === $left => '┌',
                        $row === $top && $col === $right => '┐',
                        $row === $bottom && $col === $left => '└',
                        default => '┘',
                    },
                    $isTopOrBottom => '─',
                    $isLeftOrRight => '│',
                    default => ' ',
                };
            }
        }

        $label = mb_substr((string) ($window['title'] ?? ''), 0, max(0, $right - $left - 1));
        foreach (str_split($label) as $offset => $char) {
            $col = $left + 1 + $offset;
            if ($col < $right) {
                $canvas[$top][$col] = $char;
            }
        }

        return $canvas;
    }

    private static function clamp(int $value, int $min, int $max): int
    {
        return max($min, min($max, $value));
    }
}
