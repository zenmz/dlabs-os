<?php

namespace App\Mcp\Servers;

use App\Support\McpToggleStore;
use App\Support\McpToolRegistry;
use Laravel\Mcp\Server;

/**
 * Satu MCP server yang diakses asisten AI (aichatd/ClaudeSDKClient) via HTTP. Server ini
 * MURNI agregator: tak punya tool bawaan sendiri — semua tool disumbang plugin/widget lewat
 * McpToolRegistry (widget AiChat menyumbang recall + get_desktop_context; plugin DWebEnv
 * menyumbang tool infra-nya; dst). Dengan begitu core tak hard-depend ke tabel/servis plugin.
 *
 * boot() dipanggil tiap kali server start (per request MCP) → daftar tool dibangun fresh dari
 * registry, jadi plugin yang baru terpasang (setelah octane:reload) langsung ikut terekspos.
 */
class DlabsServer extends Server
{
    protected string $name = 'DLabsOS';

    protected string $version = '1.0.0';

    protected string $instructions = <<<'MARKDOWN'
        Tool untuk asisten personal DLabsOS: mengingat obrolan lama, membaca keadaan desktop,
        dan mengoperasikan fitur plugin yang terpasang (mis. DWebEnv). Panggil tool saat
        jawaban bergantung pada memori, keadaan desktop, atau aksi di server user.
        MARKDOWN;

    protected function boot(): void
    {
        $toggles = app(McpToggleStore::class);

        if (! $toggles->globalEnabled()) {
            $this->tools = [];

            return;
        }

        $this->tools = array_values(array_filter(
            app(McpToolRegistry::class)->toolClasses(),
            fn (string $class): bool => $toggles->isToolEnabled(app($class)->name()),
        ));
    }
}
