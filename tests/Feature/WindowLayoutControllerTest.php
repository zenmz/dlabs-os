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

    public function test_show_returns_empty_windows_when_no_data(): void
    {
        $this->getJson(route('api.window-layout.show'))
            ->assertOk()
            ->assertJson(['windows' => []]);
    }

    public function test_update_stores_windows_and_show_returns_the_same(): void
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

    public function test_update_rejects_window_without_required_fields(): void
    {
        $this->putJson(route('api.window-layout.update'), ['windows' => [$this->sampleWindow(['x' => null])]])
            ->assertStatus(422)
            ->assertJsonValidationErrors(['windows.0.x']);
    }

    public function test_update_rejects_window_without_window_uid(): void
    {
        $this->putJson(route('api.window-layout.update'), ['windows' => [$this->sampleWindow(['windowUid' => null])]])
            ->assertStatus(422)
            ->assertJsonValidationErrors(['windows.0.windowUid']);
    }

    public function test_update_does_not_store_origin_id_in_setting(): void
    {
        $windows = [$this->sampleWindow()];

        $this->putJson(route('api.window-layout.update'), ['windows' => $windows, 'originId' => 'tab-xyz'])
            ->assertOk()
            ->assertJsonMissingPath('originId');

        $this->getJson(route('api.window-layout.show'))
            ->assertOk()
            ->assertJsonMissingPath('originId');
    }

    /** Window chrome geometry must SURVIVE the PUT; a missing `windows.*.chrome` rule would drop the field silently. */
    public function test_update_stores_window_chrome_geometry(): void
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

    public function test_update_accepts_window_without_chrome(): void
    {
        // an old layout (created before chrome existed) must not be rejected
        $this->putJson(route('api.window-layout.update'), ['windows' => [$this->sampleWindow()]])
            ->assertOk();
    }

    public function test_update_rejects_non_array_windows(): void
    {
        $this->putJson(route('api.window-layout.update'), ['windows' => 'bukan-array'])
            ->assertStatus(422)
            ->assertJsonValidationErrors(['windows']);
    }
}
