<?php

namespace App\Support\Daemon;

use Illuminate\Support\Facades\Process;
use RuntimeException;

/**
 * Service-manager Windows — via **Task Scheduler** (`schtasks`), bukan
 * Windows Service (SCM). Windows Service klasik butuh instalasi admin dan
 * jalan sebagai SYSTEM; task terjadwal "at logon" ber-`/RL LIMITED` adalah
 * padanan paling dekat LaunchAgent macOS (per-user, tanpa elevasi), sejalan
 * ADR-001.
 *
 * Task Scheduler tak punya field environment-variable per-task di skema
 * XML-nya, jadi tiap daemon didaftarkan lewat wrapper `.cmd` (di
 * storage/daemons/_win-tasks/{slug}.cmd) yang mengatur cwd + env lalu
 * mengeksekusi program-nya — wrapper itulah descriptor yang dibandingkan
 * untuk mendeteksi perubahan.
 */
class WindowsServiceManager implements ServiceManager
{
    public const TASK_PREFIX = 'DLabsOS-Daemon-';

    public function unitPath(string $slug): string
    {
        return $this->wrapperDir().'/'.$slug.'.cmd';
    }

    public function install(string $slug, array $rencana, bool $tulis = true): array
    {
        ['program' => $program, 'cwd' => $cwd, 'env' => $env] = $rencana;

        $script = $this->wrapperScript($cwd, $env, $program);

        $path = $this->unitPath($slug);
        $existing = is_file($path) ? file_get_contents($path) : null;
        $changed = $existing !== $script;

        if (! $tulis) {
            return ['path' => $path, 'changed' => $changed];
        }

        $dir = $this->wrapperDir();
        if (! is_dir($dir)) {
            mkdir($dir, 0755, true);
        }
        if ($changed) {
            file_put_contents($path, $script);
            $this->registerTask($slug, $path);
        }

        return ['path' => $path, 'changed' => $changed];
    }

    public function bootstrap(string $slug, bool $changed = false): void
    {
        $wrapper = $this->unitPath($slug);
        if (! is_file($wrapper)) {
            return;
        }

        if (! $this->isLoaded($slug)) {
            $this->registerTask($slug, $wrapper);
        }

        if ($changed) {
            $this->schtasks(['/End', '/TN', $this->taskName($slug)], allowFail: true);
        }

        $this->schtasks(['/Run', '/TN', $this->taskName($slug)]);
    }

    public function remove(string $slug): void
    {
        $this->schtasks(['/Delete', '/TN', $this->taskName($slug), '/F'], allowFail: true);

        $wrapper = $this->unitPath($slug);
        if (is_file($wrapper)) {
            unlink($wrapper);
        }
    }

    public function isLoaded(string $slug): bool
    {
        return $this->schtasks(['/Query', '/TN', $this->taskName($slug)], allowFail: true)->successful();
    }

    public function installedSlugs(): array
    {
        $slugs = [];
        foreach (glob($this->wrapperDir().'/*.cmd') ?: [] as $file) {
            $slugs[] = basename($file, '.cmd');
        }

        return $slugs;
    }

    // --- internal ---------------------------------------------------------

    private function taskName(string $slug): string
    {
        return self::TASK_PREFIX.$slug;
    }

    private function wrapperDir(): string
    {
        return storage_path('daemons/_win-tasks');
    }

    private function registerTask(string $slug, string $wrapperPath): void
    {
        $this->schtasks([
            '/Create', '/F',
            '/TN', $this->taskName($slug),
            '/TR', $wrapperPath,
            '/SC', 'ONLOGON',
            '/RL', 'LIMITED',
        ]);
    }

    private function schtasks(array $args, bool $allowFail = false)
    {
        $result = Process::run(array_merge(['schtasks'], $args));

        if (! $allowFail && ! $result->successful()) {
            throw new RuntimeException('schtasks '.implode(' ', $args).' gagal: '.trim($result->errorOutput() ?: $result->output()));
        }

        return $result;
    }

    private function wrapperScript(string $cwd, array $env, array $program): string
    {
        $lines = ['@echo off', 'cd /d "'.$cwd.'"'];

        foreach ($env as $key => $val) {
            $lines[] = 'set "'.$key.'='.$val.'"';
        }

        $lines[] = implode(' ', array_map(
            fn ($a) => str_contains($a, ' ') ? '"'.str_replace('"', '""', $a).'"' : $a,
            $program,
        ));

        return implode("\r\n", $lines)."\r\n";
    }
}
