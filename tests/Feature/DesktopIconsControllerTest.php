<?php

namespace Tests\Feature;

use App\Models\Setting;
use App\Support\DesktopIcons;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\TestCase;

class DesktopIconsControllerTest extends TestCase
{
    use RefreshDatabase;

    public function test_show_returns_empty_array_when_no_data(): void
    {
        $this->getJson(route('api.desktop-icons.show'))
            ->assertOk()
            ->assertJson(['items' => []]);
    }

    public function test_update_stores_slug_with_its_cell(): void
    {
        $items = [
            ['slug' => 'dtabula', 'col' => 0, 'row' => 0],
            ['slug' => 'dkit', 'col' => 1, 'row' => 3],
        ];

        $this->putJson(route('api.desktop-icons.update'), ['items' => $items])
            ->assertOk()
            ->assertJson(['items' => $items]);

        // read back via GET: a field missing from validate() is silently dropped
        $this->getJson(route('api.desktop-icons.show'))
            ->assertOk()
            ->assertJson(['items' => $items]);
    }

    public function test_update_accepts_empty_list_to_clear_desktop(): void
    {
        $this->putJson(route('api.desktop-icons.update'), [
            'items' => [['slug' => 'dkit', 'col' => 0, 'row' => 0]],
        ])->assertOk();

        $this->putJson(route('api.desktop-icons.update'), ['items' => []])->assertOk();

        $this->getJson(route('api.desktop-icons.show'))->assertOk()->assertJson(['items' => []]);
    }

    public function test_update_rejects_negative_cell(): void
    {
        $this->putJson(route('api.desktop-icons.update'), [
            'items' => [['slug' => 'dkit', 'col' => -1, 'row' => 0]],
        ])->assertStatus(422)->assertJsonValidationErrors(['items.0.col']);
    }

    public function test_update_rejects_entry_without_cell(): void
    {
        $this->putJson(route('api.desktop-icons.update'), ['items' => [['slug' => 'dkit']]])
            ->assertStatus(422)
            ->assertJsonValidationErrors(['items.0.col', 'items.0.row']);
    }

    public function test_update_rejects_duplicate_slug(): void
    {
        $this->putJson(route('api.desktop-icons.update'), [
            'items' => [
                ['slug' => 'dkit', 'col' => 0, 'row' => 0],
                ['slug' => 'dkit', 'col' => 1, 'row' => 0],
            ],
        ])->assertStatus(422)->assertJsonValidationErrors(['items.0.slug', 'items.1.slug']);
    }

    public function test_remove_helper_drops_shortcuts_of_one_slug(): void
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

    public function test_remove_helper_returns_false_when_nothing_matches(): void
    {
        Setting::create(['key' => DesktopIcons::SETTING_KEY, 'value' => [
            ['slug' => 'dkit', 'col' => 0, 'row' => 0],
        ]]);

        $this->assertFalse(DesktopIcons::remove('dummy'));
        $this->assertTrue(DesktopIcons::remove('dkit'));
    }

    public function test_remove_helper_returns_false_when_setting_missing(): void
    {
        $this->assertFalse(DesktopIcons::remove('dummy'));
    }
}
