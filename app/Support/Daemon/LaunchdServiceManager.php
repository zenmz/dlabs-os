<?php

namespace App\Support\Daemon;

use Illuminate\Support\Facades\Process;
use RuntimeException;

/**
 * Service-manager macOS — satu plist launchd per daemon di
 * ~/Library/LaunchAgents/. Logic ini identik dengan yang sebelumnya hidup
 * langsung di App\Support\DaemonManager sebelum diekstrak ke belakang
 * interface ServiceManager (perilaku macOS TIDAK berubah).
 */
class LaunchdServiceManager implements ServiceManager
{
    public const LABEL_PREFIX = 'com.dlabs.server-test.daemon.';

    public function unitPath(string $slug): string
    {
        return $this->launchAgentsDir().'/'.$this->label($slug).'.plist';
    }

    public function install(string $slug, array $rencana, bool $tulis = true): array
    {
        ['program' => $program, 'cwd' => $cwd, 'env' => $env] = $rencana;

        $label = $this->label($slug);
        $logDir = storage_path('logs');
        $xml = $this->plistXml($label, $program, $cwd, $env, [
            'out' => "{$logDir}/launchd-daemon-{$slug}.log",
            'err' => "{$logDir}/launchd-daemon-{$slug}-error.log",
        ]);

        $path = $this->unitPath($slug);
        $existing = is_file($path) ? file_get_contents($path) : null;
        $changed = $existing !== $xml;

        // --dry-run dijanjikan "aman di produksi", jadi ia tak boleh meninggalkan
        // berkas apa pun. Plist yang tertinggal untuk daemon yang sudah pindah ke
        // drunner adalah salinan kedua yang menunggu bootstrap atau login
        // berikutnya untuk menyala — dan tak ada yang akan mengaitkannya dengan
        // sebuah dry-run berhari-hari sebelumnya.
        if (! $tulis) {
            return ['path' => $path, 'changed' => $changed];
        }

        $dir = $this->launchAgentsDir();
        if (! is_dir($dir)) {
            mkdir($dir, 0755, true);
        }
        if ($changed) {
            file_put_contents($path, $xml);
        }

        return ['path' => $path, 'changed' => $changed];
    }

    public function bootstrap(string $slug, bool $changed = false): void
    {
        $plist = $this->unitPath($slug);
        if (! is_file($plist)) {
            // Tak ada rencana di sini untuk merender ulang — pemanggil (DaemonManager)
            // sudah menjamin install() dipanggil sebelum bootstrap().
            return;
        }

        if ($this->isLoaded($slug)) {
            if ($changed) {
                $this->launchctl(['kickstart', '-k', $this->domainTarget($slug)]);
            }

            return;
        }

        $this->launchctl(['bootstrap', $this->guiDomain(), $plist]);
    }

    public function remove(string $slug): void
    {
        $this->launchctl(['bootout', $this->domainTarget($slug)], allowFail: true);

        $plist = $this->unitPath($slug);
        if (is_file($plist)) {
            unlink($plist);
        }
    }

    public function isLoaded(string $slug): bool
    {
        return $this->launchctl(['print', $this->domainTarget($slug)], allowFail: true)->successful();
    }

    public function installedSlugs(): array
    {
        $slugs = [];
        foreach (glob($this->launchAgentsDir().'/'.self::LABEL_PREFIX.'*.plist') ?: [] as $file) {
            $label = basename($file, '.plist');
            $slugs[] = substr($label, strlen(self::LABEL_PREFIX));
        }

        return $slugs;
    }

    // --- internal ---------------------------------------------------------

    private function label(string $slug): string
    {
        return self::LABEL_PREFIX.$slug;
    }

    /**
     * Plist di-generate langsung ke ~/Library/LaunchAgents/ — sama seperti plist app
     * (deploy/service.sh). Ini yang bikin daemon auto-load lagi saat login/reboot.
     */
    private function launchAgentsDir(): string
    {
        return $this->home().'/Library/LaunchAgents';
    }

    private function launchctl(array $args, bool $allowFail = false)
    {
        $result = Process::run(array_merge(['launchctl'], $args));

        if (! $allowFail && ! $result->successful()) {
            throw new RuntimeException('launchctl '.implode(' ', $args).' gagal: '.trim($result->errorOutput() ?: $result->output()));
        }

        return $result;
    }

    private function guiDomain(): string
    {
        return 'gui/'.$this->uid();
    }

    private function domainTarget(string $slug): string
    {
        return $this->guiDomain().'/'.$this->label($slug);
    }

    private function uid(): int
    {
        return function_exists('posix_getuid') ? posix_getuid() : (int) getmyuid();
    }

    private function home(): string
    {
        return $_SERVER['HOME'] ?? getenv('HOME') ?: '';
    }

    private function plistXml(string $label, array $program, string $cwd, array $env, array $logs): string
    {
        $args = implode("\n", array_map(
            fn ($a) => '        <string>'.htmlspecialchars($a, ENT_XML1).'</string>',
            $program,
        ));

        $envEntries = '';
        foreach ($env as $key => $val) {
            $envEntries .= '        <key>'.htmlspecialchars($key, ENT_XML1).'</key>'."\n";
            $envEntries .= '        <string>'.htmlspecialchars($val, ENT_XML1).'</string>'."\n";
        }

        $e = fn (string $s) => htmlspecialchars($s, ENT_XML1);

        return <<<XML
        <?xml version="1.0" encoding="UTF-8"?>
        <!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN"
          "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
        <plist version="1.0">
        <dict>
            <key>Label</key>
            <string>{$e($label)}</string>

            <key>ProgramArguments</key>
            <array>
        {$args}
            </array>

            <key>WorkingDirectory</key>
            <string>{$e($cwd)}</string>

            <key>EnvironmentVariables</key>
            <dict>
        {$envEntries}    </dict>

            <key>RunAtLoad</key>
            <true/>

            <key>KeepAlive</key>
            <dict>
                <key>Crashed</key>
                <true/>
                <key>SuccessfulExit</key>
                <false/>
            </dict>

            <key>ThrottleInterval</key>
            <integer>5</integer>

            <key>StandardOutPath</key>
            <string>{$e($logs['out'])}</string>

            <key>StandardErrorPath</key>
            <string>{$e($logs['err'])}</string>
        </dict>
        </plist>
        XML;
    }
}
