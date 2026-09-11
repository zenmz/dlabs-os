<?php

namespace Tests\Feature;

use App\Models\Setting;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\TestCase;

class SidebarWidthControllerTest extends TestCase
{
    use RefreshDatabase;

    public function test_show_mengembalikan_widths_kosong_kalau_belum_ada_data(): void
    {
        $this->getJson(route('api.sidebar-widths.show'))
            ->assertOk()
            ->assertJson(['widths' => []]);
    }

    public function test_update_menyimpan_widths_dan_show_mengembalikan_yang_sama(): void
    {
        $this->putJson(route('api.sidebar-widths.update'), ['widths' => ['dproject' => 260, 'dmarket' => 208]])
            ->assertOk()
            ->assertJsonPath('widths.dproject', 260);

        $this->getJson(route('api.sidebar-widths.show'))
            ->assertOk()
            ->assertJsonPath('widths.dproject', 260)
            ->assertJsonPath('widths.dmarket', 208);

        $this->assertSame(
            ['dproject' => 260, 'dmarket' => 208],
            Setting::where('key', 'sidebar_widths')->value('value')
        );
    }

    public function test_update_menimpa_penuh_bukan_merge(): void
    {
        $this->putJson(route('api.sidebar-widths.update'), ['widths' => ['dproject' => 260]])->assertOk();
        $this->putJson(route('api.sidebar-widths.update'), ['widths' => ['dmarket' => 300]])->assertOk();

        $this->getJson(route('api.sidebar-widths.show'))
            ->assertOk()
            ->assertJsonMissingPath('widths.dproject')
            ->assertJsonPath('widths.dmarket', 300);
    }

    public function test_update_menolak_lebar_di_luar_batas(): void
    {
        $this->putJson(route('api.sidebar-widths.update'), ['widths' => ['dproject' => 40]])
            ->assertStatus(422)
            ->assertJsonValidationErrors(['widths.dproject']);

        $this->putJson(route('api.sidebar-widths.update'), ['widths' => ['dproject' => 9000]])
            ->assertStatus(422)
            ->assertJsonValidationErrors(['widths.dproject']);
    }

    public function test_update_menolak_widths_bukan_array(): void
    {
        $this->putJson(route('api.sidebar-widths.update'), ['widths' => 'bukan-array'])
            ->assertStatus(422)
            ->assertJsonValidationErrors(['widths']);
    }
}
