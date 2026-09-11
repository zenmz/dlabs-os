<?php

namespace Tests\Feature;

use App\Models\Setting;
use App\Support\DesktopIcons;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\TestCase;

class DesktopIconsControllerTest extends TestCase
{
    use RefreshDatabase;

    public function test_show_mengembalikan_array_kosong_kalau_belum_ada_data(): void
    {
        $this->getJson(route('api.desktop-icons.show'))
            ->assertOk()
            ->assertJson(['items' => []]);
    }

    public function test_update_menyimpan_slug_beserta_selnya(): void
    {
        $items = [
            ['slug' => 'dtabula', 'col' => 0, 'row' => 0],
            ['slug' => 'dkit', 'col' => 1, 'row' => 3],
        ];

        $this->putJson(route('api.desktop-icons.update'), ['items' => $items])
            ->assertOk()
            ->assertJson(['items' => $items]);

        // Lewat GET, bukan cuma respons PUT: field yang lupa didaftarkan di
        // validate() dibuang senyap dan baru ketahuan saat dibaca ulang.
        $this->getJson(route('api.desktop-icons.show'))
            ->assertOk()
            ->assertJson(['items' => $items]);
    }

    public function test_update_menerima_daftar_kosong_untuk_mengosongkan_desktop(): void
    {
        $this->putJson(route('api.desktop-icons.update'), [
            'items' => [['slug' => 'dkit', 'col' => 0, 'row' => 0]],
        ])->assertOk();

        $this->putJson(route('api.desktop-icons.update'), ['items' => []])->assertOk();

        $this->getJson(route('api.desktop-icons.show'))->assertOk()->assertJson(['items' => []]);
    }

    public function test_update_menolak_sel_negatif(): void
    {
        $this->putJson(route('api.desktop-icons.update'), [
            'items' => [['slug' => 'dkit', 'col' => -1, 'row' => 0]],
        ])->assertStatus(422)->assertJsonValidationErrors(['items.0.col']);
    }

    public function test_update_menolak_entri_tanpa_sel(): void
    {
        $this->putJson(route('api.desktop-icons.update'), ['items' => [['slug' => 'dkit']]])
            ->assertStatus(422)
            ->assertJsonValidationErrors(['items.0.col', 'items.0.row']);
    }

    public function test_update_menolak_slug_duplikat(): void
    {
        $this->putJson(route('api.desktop-icons.update'), [
            'items' => [
                ['slug' => 'dkit', 'col' => 0, 'row' => 0],
                ['slug' => 'dkit', 'col' => 1, 'row' => 0],
            ],
        ])->assertStatus(422)->assertJsonValidationErrors(['items.0.slug', 'items.1.slug']);
    }

    public function test_helper_remove_membuang_pintasan_milik_satu_slug(): void
    {
        Setting::create(['key' => DesktopIcons::SETTING_KEY, 'value' => [
            ['slug' => 'dkit', 'col' => 0, 'row' => 0],
            ['slug' => 'dummy', 'col' => 0, 'row' => 1],
        ]]);

        $this->assertTrue(DesktopIcons::remove('dummy'));

        $this->assertSame(
            [['slug' => 'dkit', 'col' => 0, 'row' => 0]],
            Setting::where('key', DesktopIcons::SETTING_KEY)->value('value'),
        );
    }

    public function test_helper_remove_mengembalikan_false_kalau_tak_ada_yang_cocok(): void
    {
        Setting::create(['key' => DesktopIcons::SETTING_KEY, 'value' => [
            ['slug' => 'dkit', 'col' => 0, 'row' => 0],
        ]]);

        $this->assertFalse(DesktopIcons::remove('dummy'));
        $this->assertTrue(DesktopIcons::remove('dkit'));
    }

    public function test_helper_remove_mengembalikan_false_kalau_setting_belum_ada(): void
    {
        $this->assertFalse(DesktopIcons::remove('dummy'));
    }
}
