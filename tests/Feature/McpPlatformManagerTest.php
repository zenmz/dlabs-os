<?php

namespace Tests\Feature;

use App\Contracts\InstalledSurfaces;
use App\Mcp\Tools\DesktopListPackagesTool;
use App\Support\McpToolRegistry;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Laravel\Mcp\Request;
use Tests\TestCase;

class McpPlatformManagerTest extends TestCase
{
    use RefreshDatabase;

    public function test_desktop_list_packages_tool_terdaftar_di_registry_core(): void
    {
        $registry = $this->app->make(McpToolRegistry::class);

        $this->assertContains(DesktopListPackagesTool::class, $registry->toolClasses());
    }

    public function test_desktop_list_packages_tool_mengembalikan_surfaces_terpasang(): void
    {
        $tool = $this->app->make(DesktopListPackagesTool::class);
        $surfaces = $this->app->make(InstalledSurfaces::class);

        $response = $tool->handle(new Request([]), $surfaces);
        $data = json_decode($response->content(), true);

        $this->assertIsArray($data);
        $this->assertArrayHasKey('plugins', $data);
        $this->assertArrayHasKey('widgets', $data);
        $this->assertArrayHasKey('total_installed', $data);
        $this->assertSame(count($data['plugins']) + count($data['widgets']), $data['total_installed']);
    }

    public function test_dsystem_mcp_api_mengembalikan_introspeksi_tools_dan_konfigurasi_clients(): void
    {
        $response = $this->getJson('/api/plugins/dsystem/mcp');

        $response->assertOk();
        $response->assertJsonStructure([
            'globalEnabled',
            'tools' => [
                '*' => [
                    'name',
                    'title',
                    'description',
                    'group',
                    'enabled',
                    'inputSchema',
                ],
            ],
            'clients' => [
                'serverUrl',
                'hasToken',
                'token',
                'snippets' => [
                    'claudeCode',
                    'cursorJson',
                ],
            ],
        ]);

        $tools = collect($response->json('tools'));
        $names = $tools->pluck('name')->all();

        $this->assertContains('desktop.list_installed_packages', $names);
        $this->assertContains('desktop.get_preferences', $names);

        $clients = $response->json('clients');
        $this->assertNotEmpty($clients['serverUrl']);
        $this->assertStringContainsString('claude mcp add dlabs', $clients['snippets']['claudeCode']);
        $this->assertStringContainsString('"mcpServers"', $clients['snippets']['cursorJson']);
    }
}
