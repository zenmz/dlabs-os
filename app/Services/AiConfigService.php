<?php

namespace App\Services;

use App\Models\Project;
use App\Models\Setting;

class AiConfigService
{
    public const PROVIDERS = ['claude', 'codex'];

    private array $binaryCache = [];
    private ?array $configCache = null;

    public function get(): array
    {
        if ($this->configCache !== null) {
            return $this->configCache;
        }

        $stored = Setting::where('key', 'ai')->value('value') ?? [];

        return $this->configCache = array_replace_recursive($this->defaults(), is_array($stored) ? $stored : []);
    }

    public function update(array $data): array
    {
        $config = array_replace_recursive($this->get(), $data);
        $config['mcp_endpoints'] = $this->normalizeMcpEndpoints($config['mcp_endpoints'] ?? []);

        foreach (self::PROVIDERS as $provider) {
            if (array_key_exists('providers', $data) && array_key_exists($provider, $data['providers'] ?? [])) {
                $config['providers'][$provider]['models'] = $data['providers'][$provider]['models'] ?? [];
                $config['providers'][$provider]['default_model'] = $data['providers'][$provider]['default_model']
                    ?? ($config['providers'][$provider]['default_model'] ?? '');
            }

            $config['providers'][$provider]['models'] = $this->normalizeModels(
                $config['providers'][$provider]['models'] ?? []
            );
        }

        Setting::updateOrCreate(
            ['key' => 'ai'],
            ['value' => $config]
        );

        return $this->configCache = $config;
    }

    public function providerStatus(): array
    {
        return [
            'claude' => [
                'label' => 'Claude Code',
                'binary' => $this->binaryPath('claude'),
                'available' => $this->binaryPath('claude') !== null,
                'models' => $this->detectModels('claude'),
                'searched_paths' => $this->candidatePaths('claude'),
                'path_env' => getenv('PATH') ?: '',
            ],
            'codex' => [
                'label' => 'Codex',
                'binary' => $this->binaryPath('codex'),
                'available' => $this->binaryPath('codex') !== null,
                'models' => $this->detectModels('codex'),
                'searched_paths' => $this->candidatePaths('codex'),
                'path_env' => getenv('PATH') ?: '',
            ],
        ];
    }

    public function binaryPath(string $provider): ?string
    {
        $cacheKey = 'resolved_' . $provider;
        if (array_key_exists($cacheKey, $this->binaryCache)) {
            return $this->binaryCache[$cacheKey];
        }

        $config = $this->get();
        $override = trim((string) ($config['providers'][$provider]['binary_path'] ?? ''));
        if ($override !== '' && $this->isRunnable($override)) {
            return $this->binaryCache[$cacheKey] = $override;
        }

        return $this->binaryCache[$cacheKey] = $this->detectBinary($provider);
    }

    public function detectModels(string $provider): array
    {
        return match ($provider) {
            'codex' => $this->detectCodexModels(),
            'claude' => $this->detectClaudeModels(),
            default => [],
        };
    }

    public function resolveForProject(Project $project): array
    {
        $config = $this->get();
        $provider = $project->ai_provider ?: ($config['default_provider'] ?? 'claude');
        $model = $project->ai_model ?: ($config['providers'][$provider]['default_model'] ?? '');
        $systemMessage = $project->ai_system_message ?: ($config['system_message'] ?? '');
        $mcpEndpoints = $project->ai_mcp_endpoints ?: ($config['mcp_endpoints'] ?? []);
        $resolvedProvider = in_array($provider, self::PROVIDERS, true) ? $provider : 'claude';

        return [
            'enabled' => (bool) ($config['enabled'] ?? false),
            'provider' => $resolvedProvider,
            'model' => (string) $model,
            'system_message' => (string) $systemMessage,
            'mcp_endpoints' => $this->normalizeMcpEndpoints($mcpEndpoints),
            'timeout' => (int) ($config['timeout'] ?? 600),
            'binary_path' => $this->binaryPath($resolvedProvider) ?? '',
            'global' => $config,
        ];
    }

    public function normalizeMcpEndpoints(array $endpoints): array
    {
        $normalized = [];

        foreach ($endpoints as $endpoint) {
            if (!is_array($endpoint)) {
                continue;
            }

            $name = trim((string) ($endpoint['name'] ?? ''));
            $url = trim((string) ($endpoint['url'] ?? ''));
            $bearerTokenEnv = trim((string) ($endpoint['bearer_token_env'] ?? ''));

            if ($name === '' && $url === '') {
                continue;
            }

            $normalized[] = [
                'name' => $name,
                'url' => $url,
                'bearer_token_env' => $bearerTokenEnv,
            ];
        }

        return array_values($normalized);
    }

    public function normalizeModels(array $models): array
    {
        return array_values(array_unique(array_filter(
            array_map(fn($model) => trim((string) $model), $models),
            fn(string $model) => $model !== ''
        )));
    }

    private function defaults(): array
    {
        return [
            'enabled' => false,
            'default_provider' => 'claude',
            'timeout' => 600,
            'system_message' => '',
            'mcp_endpoints' => [],
            'providers' => [
                'claude' => [
                    'default_model' => 'sonnet',
                    'models' => $this->detectModels('claude'),
                    'binary_path' => '',
                ],
                'codex' => [
                    'default_model' => $this->detectCodexDefaultModel() ?: 'gpt-5.5',
                    'models' => $this->detectModels('codex'),
                    'binary_path' => '',
                ],
            ],
        ];
    }

    private function detectBinary(string $binary): ?string
    {
        if (array_key_exists($binary, $this->binaryCache)) {
            return $this->binaryCache[$binary];
        }

        foreach ($this->searchDirs() as $dir) {
            foreach ($this->binaryNames($binary) as $name) {
                $candidate = $dir . '/' . $name;
                if ($this->isRunnable($candidate)) {
                    return $this->binaryCache[$binary] = $candidate;
                }
            }
        }

        return $this->binaryCache[$binary] = null;
    }

    /**
     * Nama file yang dicoba per OS. Windows memasang CLI sebagai claude.exe (installer resmi)
     * atau shim claude.cmd (npm -g), jadi nama telanjang tak pernah cocok di sana.
     */
    private function binaryNames(string $binary): array
    {
        return PHP_OS_FAMILY === 'Windows'
            ? [$binary . '.exe', $binary . '.cmd', $binary . '.bat', $binary]
            : [$binary];
    }

    /**
     * Windows tidak punya permission bit POSIX — is_executable() di sana menilai dari PATHEXT
     * dan .cmd/.bat bisa lolos atau tidak tergantung isi variabel itu. Yang menentukan cuma
     * "file-nya ada".
     */
    private function isRunnable(string $path): bool
    {
        return PHP_OS_FAMILY === 'Windows' ? is_file($path) : is_executable($path);
    }

    /**
     * Semua folder yang disisir: folder instalasi yang lazim dulu (lebih spesifik), lalu PATH
     * proses. PATH dibaca sendiri di PHP, bukan lewat `command -v` seperti dulu — command itu
     * cuma ada di shell POSIX, sedangkan Process::run() di Windows jalan lewat cmd.exe dan
     * selalu gagal di sana.
     */
    private function searchDirs(): array
    {
        $dirs = $this->candidateDirs();

        foreach (explode(PATH_SEPARATOR, (string) (getenv('PATH') ?: '')) as $dir) {
            $dir = rtrim(trim($dir), '/\\');
            if ($dir !== '') {
                $dirs[] = $dir;
            }
        }

        return array_values(array_unique($dirs));
    }

    private function candidateDirs(): array
    {
        $home = rtrim($this->homeDir(), '/\\');

        if (PHP_OS_FAMILY === 'Windows') {
            $appData = rtrim((string) (getenv('APPDATA') ?: ''), '/\\');
            $localAppData = rtrim((string) (getenv('LOCALAPPDATA') ?: ''), '/\\');

            return array_values(array_filter([
                // Installer resmi Claude Code menaruh claude.exe di sini.
                $home . '/.local/bin',
                // npm -g menaruh shim .cmd di sini.
                $appData !== '' ? $appData . '/npm' : '',
                $home . '/.volta/bin',
                $home . '/.bun/bin',
                $localAppData !== '' ? $localAppData . '/Programs/claude' : '',
            ]));
        }

        $dirs = [
            '/opt/homebrew/bin',
            '/usr/local/bin',
            $home . '/.local/bin',
            $home . '/.volta/bin',
            $home . '/.bun/bin',
            $home . '/.asdf/shims',
            $home . '/.fnm/aliases/default/bin',
        ];

        foreach (glob($home . '/.nvm/versions/node/*/bin', GLOB_ONLYDIR) ?: [] as $nvmBin) {
            $dirs[] = $nvmBin;
        }

        return $dirs;
    }

    /** Dipakai providerStatus() untuk diagnosa: folder lazim yang disisir, tanpa PATH (itu dilaporkan terpisah). */
    private function candidatePaths(string $binary): array
    {
        $paths = [];

        foreach ($this->candidateDirs() as $dir) {
            foreach ($this->binaryNames($binary) as $name) {
                $paths[] = $dir . '/' . $name;
            }
        }

        return $paths;
    }

    private function detectCodexModels(): array
    {
        $models = [];
        $path = $this->homePath('.codex/models_cache.json');

        if (is_file($path)) {
            $json = json_decode(file_get_contents($path), true);

            foreach (($json['models'] ?? []) as $model) {
                $slug = trim((string) ($model['slug'] ?? ''));
                if ($slug !== '' && ($model['visibility'] ?? 'list') === 'list') {
                    $models[] = $slug;
                }
            }
        }

        $default = $this->detectCodexDefaultModel();
        if ($default !== '') {
            array_unshift($models, $default);
        }

        return $this->normalizeModels($models ?: ['gpt-5.5', 'gpt-5.4', 'gpt-5.4-mini']);
    }

    private function detectCodexDefaultModel(): string
    {
        $path = $this->homePath('.codex/config.toml');
        if (!is_file($path)) {
            return '';
        }

        $contents = file_get_contents($path) ?: '';
        if (preg_match('/^model\s*=\s*"([^"]+)"/m', $contents, $matches)) {
            return trim($matches[1]);
        }

        return '';
    }

    private function detectClaudeModels(): array
    {
        $models = ['sonnet', 'opus'];
        $settingsPath = $this->homePath('.claude/settings.json');

        if (is_file($settingsPath)) {
            $json = json_decode(file_get_contents($settingsPath), true);
            foreach (['model', 'defaultModel'] as $key) {
                $model = trim((string) ($json[$key] ?? ''));
                if ($model !== '') {
                    array_unshift($models, $model);
                }
            }
        }

        return $this->normalizeModels($models);
    }

    /** Windows tidak punya HOME; USERPROFILE satu-satunya sumber di sana. */
    private function homeDir(): string
    {
        return (string) ($_SERVER['HOME'] ?? getenv('HOME') ?: (getenv('USERPROFILE') ?: ''));
    }

    private function homePath(string $relative): string
    {
        return rtrim($this->homeDir(), '/\\') . '/' . ltrim($relative, '/');
    }
}
