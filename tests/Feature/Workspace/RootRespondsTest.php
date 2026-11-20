<?php

namespace Tests\Feature\Workspace;

use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\TestCase;

class RootRespondsTest extends TestCase
{
    use RefreshDatabase;

    public function test_root_route_answers_200(): void
    {
        $response = $this->get('/');

        $response->assertStatus(200);
    }
}
