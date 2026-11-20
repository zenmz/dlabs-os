<?php

namespace Tests\Feature;

use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\TestCase;

class DockOrderControllerTest extends TestCase
{
    use RefreshDatabase;

    public function test_show_returns_empty_array_when_no_data(): void
    {
        $this->getJson(route('api.dock-order.show'))
            ->assertOk()
            ->assertJson(['order' => [], 'hidden' => []]);
    }

    public function test_update_stores_order_and_show_returns_the_same(): void
    {
        $order = ['dtabula', 'dwebenv', 'dkit'];

        $this->putJson(route('api.dock-order.update'), ['order' => $order])
            ->assertOk()
            ->assertJson(['order' => $order]);

        $this->getJson(route('api.dock-order.show'))
            ->assertOk()
            ->assertJson(['order' => $order]);
    }

    public function test_update_rejects_non_array_order(): void
    {
        $this->putJson(route('api.dock-order.update'), ['order' => 'bukan-array'])
            ->assertStatus(422)
            ->assertJsonValidationErrors(['order']);
    }

    public function test_update_rejects_order_with_non_string_elements(): void
    {
        $this->putJson(route('api.dock-order.update'), ['order' => ['dtabula', 123]])
            ->assertStatus(422)
            ->assertJsonValidationErrors(['order.1']);
    }

    public function test_update_rejects_order_with_duplicate_slugs(): void
    {
        $this->putJson(route('api.dock-order.update'), ['order' => ['dtabula', 'dtabula']])
            ->assertStatus(422)
            ->assertJsonValidationErrors(['order.0', 'order.1']);
    }

    public function test_update_stores_list_removed_from_dock(): void
    {
        $this->putJson(route('api.dock-order.update'), ['hidden' => ['dkit', 'dtabula']])
            ->assertOk()
            ->assertJson(['hidden' => ['dkit', 'dtabula']]);

        $this->getJson(route('api.dock-order.show'))
            ->assertOk()
            ->assertJson(['hidden' => ['dkit', 'dtabula']]);
    }

    public function test_update_hidden_does_not_clear_stored_order(): void
    {
        // two paths write the same endpoint (reorder & remove); an unsent field must not be written
        $this->putJson(route('api.dock-order.update'), ['order' => ['dtabula', 'dkit']])->assertOk();
        $this->putJson(route('api.dock-order.update'), ['hidden' => ['dkit']])->assertOk();

        $this->getJson(route('api.dock-order.show'))
            ->assertOk()
            ->assertJson(['order' => ['dtabula', 'dkit'], 'hidden' => ['dkit']]);
    }

    public function test_update_rejects_hiding_system_apps(): void
    {
        $this->putJson(route('api.dock-order.update'), ['hidden' => ['dsystem']])
            ->assertStatus(422)
            ->assertJsonValidationErrors(['hidden.0']);
    }

    public function test_update_rejects_hidden_with_duplicate_slugs(): void
    {
        $this->putJson(route('api.dock-order.update'), ['hidden' => ['dkit', 'dkit']])
            ->assertStatus(422)
            ->assertJsonValidationErrors(['hidden.0', 'hidden.1']);
    }
}
