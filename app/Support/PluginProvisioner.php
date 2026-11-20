<?php

namespace App\Support;

use Illuminate\Support\Facades\Process;
use RuntimeException;

/**
 * OS prerequisites owned by a plugin, declared in manifest.json as
 * "provision": { "script": "provision.sh", "teardown": "teardown.sh" } (paths relative to the plugin folder).
 * Scripts must be idempotent. Provisioning is expensive and needs sudo, so it is not part of the rebuild cycle:
 * it runs via `provision:sync`, `plugin:install` and `plugin:uninstall` (teardown) only.
 */
class PluginProvisioner
{
    /**
     * Installed plugins that declare a "provision" block.
     *
     * @return array<string, array{config: array, backendDir: string}> slug => info
     */
    public function discover(): array
    {
        $plugins = [];

        foreach (glob(base_path('plugins/*/manifest.json')) ?: [] as $manifestPath) {
            $manifest = json_decode((string) file_get_contents($manifestPath), true);

            if (! is_array($manifest) || empty($manifest['provision'])) {
                continue;
            }

            $slug = $manifest['slug'] ?? basename(dirname($manifestPath));
            $plugins[$slug] = [
                'config' => $manifest['provision'],
                'backendDir' => dirname($manifestPath),
            ];
        }

        return $plugins;
    }

    /**
     * Provisions all plugins (or one slug); idempotent, the plugin scripts avoid repeating work.
     *
     * @return array<string, string> summary per slug
     */
    public function sync(?string $only = null, bool $teardown = false): array
    {
        $summary = [];

        foreach ($this->discover() as $slug => $info) {
            if ($only !== null && $slug !== $only) {
                continue;
            }

            if ($teardown) {
                $summary[$slug] = $this->teardown($slug, $info) ? 'teardown ran' : 'no teardown';
            } else {
                $this->provision($slug, $info);
                $summary[$slug] = 'provisioned';
            }
        }

        return $summary;
    }

    /** Runs the plugin provision script (bash) with cwd = repo root and APP_DIR set. */
    public function provision(string $slug, ?array $info = null): void
    {
        $info ??= $this->discover()[$slug] ?? throw new RuntimeException("Plugin \"{$slug}\" has no provision block.");
        $script = $info['config']['script'] ?? null;

        if (! $script) {
            throw new RuntimeException("Plugin \"{$slug}\": provision block without a \"script\" field.");
        }

        $this->runScript($slug, $info['backendDir'], $script);
    }

    /** Runs the plugin teardown if declared; false when there is none. */
    public function teardown(string $slug, ?array $info = null): bool
    {
        $info ??= $this->discover()[$slug] ?? null;

        if (! $info) {
            return false;
        }

        $script = $info['config']['teardown'] ?? null;

        if (! $script) {
            return false;
        }

        $this->runScript($slug, $info['backendDir'], $script);

        return true;
    }

    private function runScript(string $slug, string $backendDir, string $script): void
    {
        $path = $backendDir.'/'.$script;

        if (! is_file($path)) {
            throw new RuntimeException("Provision script of plugin \"{$slug}\" not found: {$path}");
        }

        if (PHP_OS_FAMILY === 'Windows' && ! BinaryFinder::exists('bash')) {
            throw new RuntimeException("Provisioning plugin \"{$slug}\" needs bash, which is not on the Windows PATH. Install Git Bash or put bash on PATH.");
        }

        $result = Process::path(base_path())
            ->env([
                'PATH' => $this->buildPath(),
                'APP_DIR' => base_path(),
                'NONINTERACTIVE' => '1',
            ])
            ->timeout(1800)
            ->tty(false)
            ->run(['bash', $path]);

        if (! $result->successful()) {
            throw new RuntimeException("Provisioning plugin \"{$slug}\" failed (`{$script}`):\n".trim($result->errorOutput() ?: $result->output()));
        }
    }

    /** Full PATH for provision scripts (brew/php/node). */
    private function buildPath(): string
    {
        $home = $_SERVER['HOME'] ?? getenv('HOME') ?: '';
        $candidates = $home ? glob($home.'/.nvm/versions/node/*/bin') : [];
        $nodeBin = $candidates ? end($candidates) : null;

        if (PHP_OS_FAMILY === 'Windows') {
            return implode(PATH_SEPARATOR, array_filter([
                $nodeBin,
                getenv('PATH') ?: '',
            ]));
        }

        $osCandidates = PHP_OS_FAMILY === 'Linux'
            ? ['/home/linuxbrew/.linuxbrew/bin']
            : ['/opt/homebrew/bin', '/opt/homebrew/sbin', '/opt/homebrew/opt/php@8.5/bin'];

        return implode(PATH_SEPARATOR, array_filter([
            $nodeBin,
            ...$osCandidates,
            getenv('PATH') ?: '/usr/bin:/bin:/usr/sbin:/sbin',
        ]));
    }
}
