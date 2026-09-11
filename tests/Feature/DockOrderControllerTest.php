<?php

namespace Tests\Feature;

use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\TestCase;

class DockOrderControllerTest extends TestCase
{
    use RefreshDatabase;

    public function test_show_mengembalikan_array_kosong_kalau_belum_ada_data(): void
    {
        $this->getJson(route('api.dock-order.show'))
            ->assertOk()
            ->assertJson(['order' => [], 'hidden' => []]);
    }

    public function test_update_menyimpan_order_dan_show_mengembalikan_order_yang_sama(): void
    {
        $order = ['dtabula', 'dwebenv', 'dkit'];

        $this->putJson(route('api.dock-order.update'), ['order' => $order])
            ->assertOk()
            ->assertJson(['order' => $order]);

        $this->getJson(route('api.dock-order.show'))
            ->assertOk()
            ->assertJson(['order' => $order]);
    }

    public function test_update_menolak_order_bukan_array(): void
    {
        $this->putJson(route('api.dock-order.update'), ['order' => 'bukan-array'])
            ->assertStatus(422)
            ->assertJsonValidationErrors(['order']);
    }

    public function test_update_menolak_order_berisi_elemen_non_string(): void
    {
        $this->putJson(route('api.dock-order.update'), ['order' => ['dtabula', 123]])
            ->assertStatus(422)
            ->assertJsonValidationErrors(['order.1']);
    }

    public function test_update_menolak_order_berisi_slug_duplikat(): void
    {
        $this->putJson(route('api.dock-order.update'), ['order' => ['dtabula', 'dtabula']])
            ->assertStatus(422)
            ->assertJsonValidationErrors(['order.0', 'order.1']);
    }

    public function test_update_menyimpan_daftar_dicabut_dari_dock(): void
    {
        $this->putJson(route('api.dock-order.update'), ['hidden' => ['dkit', 'dtabula']])
            ->assertOk()
            ->assertJson(['hidden' => ['dkit', 'dtabula']]);

        $this->getJson(route('api.dock-order.show'))
            ->assertOk()
            ->assertJson(['hidden' => ['dkit', 'dtabula']]);
    }

    public function test_update_hidden_tidak_mengosongkan_order_yang_sudah_tersimpan(): void
    {
        // Dua jalur menulis endpoint yang sama (reorder & cabut). Kalau field yang
        // tak dikirim ikut ditulis, satu jalur akan menghapus hasil jalur lain.
        $this->putJson(route('api.dock-order.update'), ['order' => ['dtabula', 'dkit']])->assertOk();
        $this->putJson(route('api.dock-order.update'), ['hidden' => ['dkit']])->assertOk();

        $this->getJson(route('api.dock-order.show'))
            ->assertOk()
            ->assertJson(['order' => ['dtabula', 'dkit'], 'hidden' => ['dkit']]);
    }

    public function test_update_menolak_menyembunyikan_aplikasi_sistem(): void
    {
        $this->putJson(route('api.dock-order.update'), ['hidden' => ['dsystem']])
            ->assertStatus(422)
            ->assertJsonValidationErrors(['hidden.0']);
    }

    public function test_update_menolak_hidden_berisi_slug_duplikat(): void
    {
        $this->putJson(route('api.dock-order.update'), ['hidden' => ['dkit', 'dkit']])
            ->assertStatus(422)
            ->assertJsonValidationErrors(['hidden.0', 'hidden.1']);
    }
}
