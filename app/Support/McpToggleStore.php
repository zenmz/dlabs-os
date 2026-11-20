<?php

namespace App\Support;

use App\Models\Setting;

/** Global and per-tool toggles for the MCP server; queried fresh each call so changes apply without octane:reload. */
class McpToggleStore
{
    private const SETTING_KEY = 'mcp_tool_toggles';

    /** @return array{enabled: bool, disabled: array<int, string>} */
    public function state(): array
    {
        $stored = Setting::where('key', self::SETTING_KEY)->value('value');

        return [
            'enabled' => (bool) ($stored['enabled'] ?? true),
            'disabled' => array_values($stored['disabled'] ?? []),
        ];
    }

    public function globalEnabled(): bool
    {
        return $this->state()['enabled'];
    }

    public function isToolEnabled(string $toolName): bool
    {
        return ! in_array($toolName, $this->state()['disabled'], true);
    }

    public function setGlobalEnabled(bool $enabled): void
    {
        $this->save(['enabled' => $enabled] + $this->state());
    }

    public function setToolEnabled(string $toolName, bool $enabled): void
    {
        $state = $this->state();
        $disabled = array_diff($state['disabled'], [$toolName]);

        if (! $enabled) {
            $disabled[] = $toolName;
        }

        $this->save(['enabled' => $state['enabled'], 'disabled' => array_values(array_unique($disabled))]);
    }

    private function save(array $value): void
    {
        Setting::updateOrCreate(['key' => self::SETTING_KEY], ['value' => $value]);
    }
}
