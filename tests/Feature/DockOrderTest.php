<?php

namespace Tests\Feature;

use App\Models\Setting;
use App\Support\DockOrder;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\TestCase;

class DockOrderTest extends TestCase
{
    use RefreshDatabase;

    public function test_remove_membuang_slug_dan_menjaga_urutan(): void
    {
        Setting::create(['key' => DockOrder::SETTING_KEY, 'value' => ['dkit', 'dtabula', 'dwebenv', 'dummy']]);

        $this->assertTrue(DockOrder::remove('dtabula'));

        $this->assertSame(
            ['dkit', 'dwebenv', 'dummy'],
            Setting::where('key', DockOrder::SETTING_KEY)->value('value'),
        );
    }

    public function test_remove_mengembalikan_false_kalau_slug_tak_ada(): void
    {
        Setting::create(['key' => DockOrder::SETTING_KEY, 'value' => ['dkit', 'dwebenv']]);

        $this->assertFalse(DockOrder::remove('dummy'));

        $this->assertSame(['dkit', 'dwebenv'], Setting::where('key', DockOrder::SETTING_KEY)->value('value'));
    }

    public function test_remove_mengembalikan_false_kalau_setting_belum_ada(): void
    {
        $this->assertFalse(DockOrder::remove('dummy'));
    }

    public function test_remove_hidden_membuang_slug_dari_daftar_dicabut(): void
    {
        Setting::create(['key' => DockOrder::HIDDEN_KEY, 'value' => ['dkit', 'dummy']]);

        $this->assertTrue(DockOrder::removeHidden('dummy'));

        $this->assertSame(['dkit'], Setting::where('key', DockOrder::HIDDEN_KEY)->value('value'));
    }

    public function test_remove_hidden_tidak_menyentuh_urutan_dock(): void
    {
        Setting::create(['key' => DockOrder::SETTING_KEY, 'value' => ['dkit', 'dummy']]);
        Setting::create(['key' => DockOrder::HIDDEN_KEY, 'value' => ['dummy']]);

        DockOrder::removeHidden('dummy');

        $this->assertSame(['dkit', 'dummy'], Setting::where('key', DockOrder::SETTING_KEY)->value('value'));
    }

    public function test_remove_hidden_mengembalikan_false_kalau_setting_belum_ada(): void
    {
        $this->assertFalse(DockOrder::removeHidden('dummy'));
    }
}
