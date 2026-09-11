<?php

namespace Tests\Feature;

use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\TestCase;

class WindowLayoutControllerTest extends TestCase
{
    use RefreshDatabase;

    private function sampleWindow(array $overrides = []): array
    {
        return array_merge([
            'windowUid' => 'win-'.bin2hex(random_bytes(8)),
            'pluginSlug' => 'dcode',
            'instanceKey' => null,
            'title' => 'DCode',
            'x' => 80,
            'y' => 60,
            'width' => 1100,
            'height' => 700,
            'zIndex' => 3,
            'minimized' => false,
            'args' => null,
        ], $overrides);
    }

    public function test_show_mengembalikan_windows_kosong_kalau_belum_ada_data(): void
    {
        $this->getJson(route('api.window-layout.show'))
            ->assertOk()
            ->assertJson(['windows' => []]);
    }

    public function test_update_menyimpan_windows_dan_show_mengembalikan_yang_sama(): void
    {
        $windows = [$this->sampleWindow(['windowUid' => 'win-abc123'])];

        $this->putJson(route('api.window-layout.update'), ['windows' => $windows, 'viewport' => ['width' => 1440, 'height' => 900]])
            ->assertOk()
            ->assertJsonPath('windows.0.windowUid', 'win-abc123')
            ->assertJsonPath('windows.0.pluginSlug', 'dcode')
            ->assertJsonPath('viewport.width', 1440);

        $this->getJson(route('api.window-layout.show'))
            ->assertOk()
            ->assertJsonPath('windows.0.windowUid', 'win-abc123')
            ->assertJsonPath('windows.0.pluginSlug', 'dcode')
            ->assertJsonPath('windows.0.zIndex', 3);
    }

    public function test_update_menolak_window_tanpa_field_wajib(): void
    {
        $this->putJson(route('api.window-layout.update'), ['windows' => [$this->sampleWindow(['x' => null])]])
            ->assertStatus(422)
            ->assertJsonValidationErrors(['windows.0.x']);
    }

    public function test_update_menolak_window_tanpa_window_uid(): void
    {
        $this->putJson(route('api.window-layout.update'), ['windows' => [$this->sampleWindow(['windowUid' => null])]])
            ->assertStatus(422)
            ->assertJsonValidationErrors(['windows.0.windowUid']);
    }

    public function test_update_tidak_menyimpan_origin_id_ke_setting(): void
    {
        $windows = [$this->sampleWindow()];

        $this->putJson(route('api.window-layout.update'), ['windows' => $windows, 'originId' => 'tab-xyz'])
            ->assertOk()
            ->assertJsonMissingPath('originId');

        $this->getJson(route('api.window-layout.show'))
            ->assertOk()
            ->assertJsonMissingPath('originId');
    }

    /**
     * Geometri chrome window (lebar & lipat panel inspector) harus BERTAHAN melewati
     * PUT. Ini bukan tes formalitas: validate() cuma mengembalikan key yang
     * dideklarasikan, jadi kalau rule `windows.*.chrome` lupa ditulis, field-nya
     * dibuang DIAM-DIAM — tanpa error, tanpa gejala, sampai user sadar lebar
     * panelnya lupa terus tiap reload.
     */
    public function test_update_menyimpan_geometri_chrome_window(): void
    {
        $windows = [$this->sampleWindow([
            'windowUid' => 'win-chrome',
            'chrome' => ['inspectorWidth' => 420, 'inspectorCollapsed' => true],
        ])];

        $this->putJson(route('api.window-layout.update'), ['windows' => $windows])
            ->assertOk()
            ->assertJsonPath('windows.0.chrome.inspectorWidth', 420);

        $this->getJson(route('api.window-layout.show'))
            ->assertOk()
            ->assertJsonPath('windows.0.chrome.inspectorWidth', 420)
            ->assertJsonPath('windows.0.chrome.inspectorCollapsed', true);
    }

    public function test_update_menerima_window_tanpa_chrome(): void
    {
        // Layout lama (dibuat sebelum chrome ada) tak boleh ditolak.
        $this->putJson(route('api.window-layout.update'), ['windows' => [$this->sampleWindow()]])
            ->assertOk();
    }

    public function test_update_menolak_windows_bukan_array(): void
    {
        $this->putJson(route('api.window-layout.update'), ['windows' => 'bukan-array'])
            ->assertStatus(422)
            ->assertJsonValidationErrors(['windows']);
    }
}
