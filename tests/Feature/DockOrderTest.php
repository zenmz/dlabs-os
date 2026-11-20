<?php

namespace Tests\Feature;

use App\Models\Setting;
use App\Support\DockOrder;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\TestCase;

class DockOrderTest extends TestCase
{
    use RefreshDatabase;

    public function test_remove_drops_slug_and_keeps_order(): void
    {
        Setting::create(['key' => DockOrder::SETTING_KEY, 'value' => ['dkit', 'dtabula', 'dwebenv', 'dummy']]);

        $this->assertTrue(DockOrder::remove('dtabula'));

        $this->assertSame(
            ['dkit', 'dwebenv', 'dummy'],
            Setting::where('key', DockOrder::SETTING_KEY)->value('value'),
        );
    }

    public function test_remove_returns_false_when_slug_missing(): void
    {
        Setting::create(['key' => DockOrder::SETTING_KEY, 'value' => ['dkit', 'dwebenv']]);

        $this->assertFalse(DockOrder::remove('dummy'));

        $this->assertSame(['dkit', 'dwebenv'], Setting::where('key', DockOrder::SETTING_KEY)->value('value'));
    }

    public function test_remove_returns_false_when_setting_missing(): void
    {
        $this->assertFalse(DockOrder::remove('dummy'));
    }

    public function test_remove_hidden_drops_slug_from_removed_list(): void
    {
        Setting::create(['key' => DockOrder::HIDDEN_KEY, 'value' => ['dkit', 'dummy']]);

        $this->assertTrue(DockOrder::removeHidden('dummy'));

        $this->assertSame(['dkit'], Setting::where('key', DockOrder::HIDDEN_KEY)->value('value'));
    }

    public function test_remove_hidden_does_not_touch_dock_order(): void
    {
        Setting::create(['key' => DockOrder::SETTING_KEY, 'value' => ['dkit', 'dummy']]);
        Setting::create(['key' => DockOrder::HIDDEN_KEY, 'value' => ['dummy']]);

        DockOrder::removeHidden('dummy');

        $this->assertSame(['dkit', 'dummy'], Setting::where('key', DockOrder::SETTING_KEY)->value('value'));
    }

    public function test_remove_hidden_returns_false_when_setting_missing(): void
    {
        $this->assertFalse(DockOrder::removeHidden('dummy'));
    }
}
