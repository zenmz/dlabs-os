<?php

namespace App\Support\Daemon;

use App\Support\BinaryFinder;
use App\Support\DaemonManager;
use Illuminate\Support\Facades\Process;
use RuntimeException;

/**
 * Pendaftaran `drunnerd` sendiri ke service-manager OS — launchd, systemd user,
 * atau Task Scheduler.
 *
 * SENGAJA TIDAK memakai ServiceManager, walau bentuknya mirip. Dua alasan, dan
 * keduanya bergejala senyap:
 *
 * 1. Namespace. Ketiga ServiceManager menurunkan `installedSlugs()` dari prefix
 *    descriptor-nya (`com.dlabs.server-test.daemon.*`, `dlabsos-daemon-*`,
 *    `_win-tasks/*.cmd`), dan orphan sweep di DaemonManager::sync() melepas tiap
 *    slug yang tak ada di discover(). Runner tak pernah ada di discover() — ia
 *    sengaja tak punya blok "daemon" supaya tak mengawasi dirinya sendiri — jadi
 *    mendaftarkannya di prefix itu berarti sync() berikutnya mencabut pengawas
 *    seluruh mesin, dan melaporkannya sebagai "orphan → dilepas".
 * 2. Semantik restart. Plist daemon memakai KeepAlive {SuccessfulExit: false};
 *    runner memakai KeepAlive polos. Yang di bawah runner adalah SELURUH daemon
 *    DLabsOS, jadi runner yang keluar dengan kode 0 (mis. kena SIGTERM) harus
 *    tetap dibangkitkan — kalau tidak, mesin tertinggal tanpa pengawas tanpa
 *    satu pun tanda.
 */
class RunnerService
{
    public const DEFAULT_LABEL = 'com.dlabs.server-test.runner';

    public const DEFAULT_ADDR = '127.0.0.1:3034';

    /**
     * Runner yang gagal menyala karena kuncinya masih dipegang instans sebelumnya
     * keluar dengan kode 3, dan kunci itu baru dinyatakan basi sesudah 15 detik —
     * throttle yang lebih pendek cuma menghasilkan percobaan yang pasti gagal.
     */
    private const THROTTLE_SECONDS = 10;

    public function __construct(
        private readonly string $label = self::DEFAULT_LABEL,
        private readonly string $addr = self::DEFAULT_ADDR,
    ) {}

    /** Argv, cwd, dan env runner — turunan base_path(), bukan path yang ditulis tangan. */
    public function rencana(): array
    {
        return [
            'program' => [
                $this->binaryPath(),
                'serve',
                '--root', base_path(),
                '--addr', $this->addr,
            ],
            'cwd' => base_path(),
            'env' => ['PATH' => app(DaemonManager::class)->runtimePath()],
        ];
    }

    public function binaryPath(): string
    {
        return storage_path('daemons/drunner/drunnerd'.(PHP_OS_FAMILY === 'Windows' ? '.exe' : ''));
    }

    public function unitPath(): string
    {
        return match (PHP_OS_FAMILY) {
            'Windows' => storage_path('daemons/drunner/'.$this->label.'.cmd'),
            'Linux' => $this->home().'/.config/systemd/user/'.$this->label.'.service',
            default => $this->home().'/Library/LaunchAgents/'.$this->label.'.plist',
        };
    }

    /**
     * @return array{path: string, changed: bool}
     */
    public function install(bool $tulis = true): array
    {
        $descriptor = $this->render();
        $path = $this->unitPath();

        $existing = is_file($path) ? file_get_contents($path) : null;
        $changed = $existing !== $descriptor;

        if (! $tulis) {
            return ['path' => $path, 'changed' => $changed];
        }

        $dir = dirname($path);
        if (! is_dir($dir)) {
            mkdir($dir, 0755, true);
        }

        if ($changed) {
            file_put_contents($path, $descriptor);

            if (PHP_OS_FAMILY === 'Linux' && $this->serviceManagerTersedia()) {
                $this->systemctl(['daemon-reload']);
            }
        }

        return ['path' => $path, 'changed' => $changed];
    }

    /**
     * Apakah service-manager OS ini benar-benar ada.
     *
     * Container Linux tak punya systemd, dan itu bukan kerusakan melainkan keadaan yang
     * wajar. Pemasangan tak boleh berhenti karenanya — seluruh langkah lain sudah selesai,
     * dan yang tersisa hanya "siapa yang menyalakan runner saat boot".
     */
    public function serviceManagerTersedia(): bool
    {
        $bin = match (PHP_OS_FAMILY) {
            'Windows' => 'schtasks',
            'Linux' => 'systemctl',
            default => 'launchctl',
        };

        // Lewat BinaryFinder, bukan `command -v`: yang terakhir cuma ada di shell POSIX, dan
        // di Windows ia selalu gagal — membuat schtasks yang ADA terbaca sebagai tak ada.
        return BinaryFinder::ada($bin);
    }

    /** Perintah untuk menjalankan runner dengan tangan, saat tak ada service-manager. */
    public function perintahManual(): string
    {
        return implode(' ', array_map(
            fn (string $a) => str_contains($a, ' ') ? '"'.$a.'"' : $a,
            $this->rencana()['program'],
        ));
    }

    public function bootstrap(bool $changed = false): void
    {
        $path = $this->unitPath();
        if (! is_file($path)) {
            throw new RuntimeException("Descriptor runner belum ada: {$path} — jalankan install() dulu.");
        }

        match (PHP_OS_FAMILY) {
            'Windows' => $this->bootstrapWindows($path, $changed),
            'Linux' => $this->bootstrapSystemd($changed),
            default => $this->bootstrapLaunchd($path, $changed),
        };
    }

    public function remove(): void
    {
        match (PHP_OS_FAMILY) {
            'Windows' => $this->schtasks(['/Delete', '/TN', $this->label, '/F'], allowFail: true),
            'Linux' => $this->systemctl(['disable', '--now', $this->label.'.service'], allowFail: true),
            default => $this->launchctl(['bootout', $this->domainTarget()], allowFail: true),
        };

        $path = $this->unitPath();
        if (is_file($path)) {
            unlink($path);

            if (PHP_OS_FAMILY === 'Linux') {
                $this->systemctl(['daemon-reload'], allowFail: true);
            }
        }
    }

    public function isLoaded(): bool
    {
        return match (PHP_OS_FAMILY) {
            'Windows' => $this->schtasks(['/Query', '/TN', $this->label], allowFail: true)->successful(),
            'Linux' => $this->systemctl(['is-active', $this->label.'.service'], allowFail: true)->successful(),
            default => $this->launchctl(['print', $this->domainTarget()], allowFail: true)->successful(),
        };
    }

    // --- render -----------------------------------------------------------

    public function render(): string
    {
        ['program' => $program, 'cwd' => $cwd, 'env' => $env] = $this->rencana();

        return match (PHP_OS_FAMILY) {
            'Windows' => $this->cmdWrapper($program, $cwd, $env),
            'Linux' => $this->systemdUnit($program, $cwd, $env),
            default => $this->launchdPlist($program, $cwd, $env),
        };
    }

    private function launchdPlist(array $program, string $cwd, array $env): string
    {
        $e = fn (string $s) => htmlspecialchars($s, ENT_XML1);
        $logDir = storage_path('logs');

        $args = implode("\n", array_map(fn ($a) => '        <string>'.$e((string) $a).'</string>', $program));

        $envEntries = '';
        foreach ($env as $key => $val) {
            $envEntries .= '        <key>'.$e($key)."</key>\n        <string>".$e((string) $val)."</string>\n";
        }

        $throttle = self::THROTTLE_SECONDS;

        return <<<XML
        <?xml version="1.0" encoding="UTF-8"?>
        <!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN"
          "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
        <plist version="1.0">
        <dict>
            <key>Label</key>
            <string>{$e($this->label)}</string>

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
            <true/>

            <key>ThrottleInterval</key>
            <integer>{$throttle}</integer>

            <key>StandardOutPath</key>
            <string>{$e($logDir)}/launchd-runner.log</string>

            <key>StandardErrorPath</key>
            <string>{$e($logDir)}/launchd-runner-error.log</string>
        </dict>
        </plist>
        XML;
    }

    private function systemdUnit(array $program, string $cwd, array $env): string
    {
        $quote = fn (string $v) => $v === '' || str_contains($v, ' ') || str_contains($v, '"')
            ? '"'.str_replace('"', '\\"', $v).'"'
            : $v;

        $exec = implode(' ', array_map($quote, $program));
        $logDir = storage_path('logs');

        $environment = '';
        foreach ($env as $key => $val) {
            $environment .= 'Environment='.$quote($key.'='.$val)."\n";
        }

        $throttle = self::THROTTLE_SECONDS;

        // Restart=always, bukan on-failure: padanan KeepAlive polos di launchd,
        // untuk alasan yang sama — lihat catatan kelas.
        return <<<UNIT
        [Unit]
        Description=DLabsOS process runner (drunnerd)

        [Service]
        Type=simple
        ExecStart={$exec}
        WorkingDirectory={$cwd}
        {$environment}Restart=always
        RestartSec={$throttle}
        StandardOutput=append:{$logDir}/systemd-runner.log
        StandardError=append:{$logDir}/systemd-runner-error.log

        [Install]
        WantedBy=default.target

        UNIT;
    }

    private function cmdWrapper(array $program, string $cwd, array $env): string
    {
        $lines = ['@echo off', 'cd /d "'.$cwd.'"'];

        foreach ($env as $key => $val) {
            $lines[] = 'set "'.$key.'='.$val.'"';
        }

        $lines[] = implode(' ', array_map(
            fn ($a) => str_contains((string) $a, ' ') ? '"'.str_replace('"', '""', (string) $a).'"' : (string) $a,
            $program,
        ));

        return implode("\r\n", $lines)."\r\n";
    }

    // --- bootstrap per-OS -------------------------------------------------

    private function bootstrapLaunchd(string $path, bool $changed): void
    {
        if ($this->isLoaded()) {
            if ($changed) {
                $this->launchctl(['kickstart', '-k', $this->domainTarget()]);
            }

            return;
        }

        $this->launchctl(['bootstrap', 'gui/'.$this->uid(), $path]);
    }

    private function bootstrapSystemd(bool $changed): void
    {
        if ($this->isLoaded()) {
            if ($changed) {
                $this->systemctl(['restart', $this->label.'.service']);
            }

            return;
        }

        $this->systemctl(['enable', '--now', $this->label.'.service']);
    }

    private function bootstrapWindows(string $path, bool $changed): void
    {
        if (! $this->isLoaded()) {
            $this->schtasks([
                '/Create', '/F',
                '/TN', $this->label,
                '/TR', $path,
                '/SC', 'ONLOGON',
                '/RL', 'LIMITED',
            ]);
        } elseif ($changed) {
            $this->schtasks(['/End', '/TN', $this->label], allowFail: true);
        }

        $this->schtasks(['/Run', '/TN', $this->label]);
    }

    // --- internal ---------------------------------------------------------

    private function launchctl(array $args, bool $allowFail = false)
    {
        return $this->jalankan('launchctl', $args, $allowFail);
    }

    private function systemctl(array $args, bool $allowFail = false)
    {
        return $this->jalankan('systemctl', array_merge(['--user'], $args), $allowFail);
    }

    private function schtasks(array $args, bool $allowFail = false)
    {
        return $this->jalankan('schtasks', $args, $allowFail);
    }

    private function jalankan(string $bin, array $args, bool $allowFail)
    {
        $result = Process::run(array_merge([$bin], $args));

        if (! $allowFail && ! $result->successful()) {
            throw new RuntimeException($bin.' '.implode(' ', $args).' gagal: '.trim($result->errorOutput() ?: $result->output()));
        }

        return $result;
    }

    private function domainTarget(): string
    {
        return 'gui/'.$this->uid().'/'.$this->label;
    }

    private function uid(): int
    {
        if (PHP_OS_FAMILY === 'Windows') {
            return 0;
        }

        return function_exists('posix_getuid') ? posix_getuid() : (int) getmyuid();
    }

    private function home(): string
    {
        return $_SERVER['HOME'] ?? getenv('HOME') ?: (getenv('USERPROFILE') ?: '');
    }
}
