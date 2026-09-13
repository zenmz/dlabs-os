<?php

namespace App\Support\Daemon;

use Illuminate\Support\Facades\Process;
use RuntimeException;

/**
 * Service-manager Linux — satu unit systemd **user-level** per daemon di
 * ~/.config/systemd/user/. Sengaja user-level (bukan system unit di
 * /etc/systemd/system/), sejalan ADR-001: single-user, tanpa privilege
 * elevation. Padanan langsung dari LaunchdServiceManager macOS.
 */
class SystemdServiceManager implements ServiceManager
{
    public const UNIT_PREFIX = 'dlabsos-daemon-';

    public function unitPath(string $slug): string
    {
        return $this->unitDir().'/'.$this->unitName($slug);
    }

    public function install(string $slug, array $rencana, bool $tulis = true): array
    {
        ['program' => $program, 'cwd' => $cwd, 'env' => $env] = $rencana;

        $logDir = storage_path('logs');
        $unit = $this->unitFile($program, $cwd, $env, [
            'out' => "{$logDir}/systemd-daemon-{$slug}.log",
            'err' => "{$logDir}/systemd-daemon-{$slug}-error.log",
        ]);

        $path = $this->unitPath($slug);
        $existing = is_file($path) ? file_get_contents($path) : null;
        $changed = $existing !== $unit;

        if (! $tulis) {
            return ['path' => $path, 'changed' => $changed];
        }

        $dir = $this->unitDir();
        if (! is_dir($dir)) {
            mkdir($dir, 0755, true);
        }
        if ($changed) {
            file_put_contents($path, $unit);
            $this->systemctl(['daemon-reload']);
        }

        return ['path' => $path, 'changed' => $changed];
    }

    public function bootstrap(string $slug, bool $changed = false): void
    {
        $unit = $this->unitPath($slug);
        if (! is_file($unit)) {
            return;
        }

        if ($this->isLoaded($slug)) {
            if ($changed) {
                $this->systemctl(['restart', $this->unitName($slug)]);
            }

            return;
        }

        $this->systemctl(['enable', '--now', $this->unitName($slug)]);
    }

    public function remove(string $slug): void
    {
        $this->systemctl(['disable', '--now', $this->unitName($slug)], allowFail: true);

        $unit = $this->unitPath($slug);
        if (is_file($unit)) {
            unlink($unit);
            $this->systemctl(['daemon-reload'], allowFail: true);
        }
    }

    public function isLoaded(string $slug): bool
    {
        return $this->systemctl(['is-active', $this->unitName($slug)], allowFail: true)->successful();
    }

    public function installedSlugs(): array
    {
        $slugs = [];
        foreach (glob($this->unitDir().'/'.self::UNIT_PREFIX.'*.service') ?: [] as $file) {
            $name = basename($file, '.service');
            $slugs[] = substr($name, strlen(self::UNIT_PREFIX));
        }

        return $slugs;
    }

    // --- internal ---------------------------------------------------------

    private function unitName(string $slug): string
    {
        return self::UNIT_PREFIX.$slug.'.service';
    }

    private function unitDir(): string
    {
        return $this->home().'/.config/systemd/user';
    }

    private function systemctl(array $args, bool $allowFail = false)
    {
        $result = Process::run(array_merge(['systemctl', '--user'], $args));

        if (! $allowFail && ! $result->successful()) {
            throw new RuntimeException('systemctl --user '.implode(' ', $args).' gagal: '.trim($result->errorOutput() ?: $result->output()));
        }

        return $result;
    }

    private function home(): string
    {
        return $_SERVER['HOME'] ?? getenv('HOME') ?: '';
    }

    private function unitFile(array $program, string $cwd, array $env, array $logs): string
    {
        $exec = implode(' ', array_map($this->quote(...), $program));

        $environment = '';
        foreach ($env as $key => $val) {
            $environment .= "Environment={$this->quote($key.'='.$val)}\n";
        }

        return <<<UNIT
        [Unit]
        Description=DLabsOS daemon ({$cwd})

        [Service]
        Type=simple
        ExecStart={$exec}
        WorkingDirectory={$cwd}
        {$environment}Restart=on-failure
        RestartSec=5
        StandardOutput=append:{$logs['out']}
        StandardError=append:{$logs['err']}

        [Install]
        WantedBy=default.target

        UNIT;
    }

    /** Quoting ala systemd unit file: bungkus dengan kutip dua kalau ada spasi. */
    private function quote(string $value): string
    {
        if ($value === '' || str_contains($value, ' ') || str_contains($value, '"')) {
            return '"'.str_replace('"', '\\"', $value).'"';
        }

        return $value;
    }
}
