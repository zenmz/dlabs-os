<?php

namespace Tests\Feature;

use App\Support\CoreBundle;
use App\Support\Daemon\BuildTarget;
use App\Support\Daemon\LaunchdServiceManager;
use App\Support\Daemon\RunnerService;
use App\Support\Daemon\SystemdServiceManager;
use App\Support\PluginLifecycle;
use Tests\TestCase;

/** Guards the native release path: the artifact built by `core:bundle` and the runner registration its installer uses. */
class CoreBundleTest extends TestCase
{
    /** Assembly must not write into the working tree; the image path prunes packages by deleting folders. */
    public function test_staging_inside_working_tree_is_rejected(): void
    {
        $this->artisan('core:bundle', ['--staging' => base_path('storage/app/staging-uji')])
            ->expectsOutputToContain('Staging directory is inside the working tree')
            ->assertExitCode(1);
    }

    /** A path disguised with `..` is rejected too. */
    public function test_staging_disguised_via_dotdot_is_also_rejected(): void
    {
        $this->artisan('core:bundle', ['--staging' => base_path('storage/../storage/app/staging-uji')])
            ->expectsOutputToContain('Staging directory is inside the working tree')
            ->assertExitCode(1);
    }

    public function test_target_is_derived_from_machine_not_option(): void
    {
        $host = CoreBundle::host();

        $this->assertContains($host['os'], ['darwin', 'linux', 'windows']);
        $this->assertNotSame('', $host['arch']);
        $this->assertStringContainsString(
            $host['os'].'-'.$host['arch'],
            CoreBundle::artifactName('1.2.3'),
        );
    }

    /** The runner descriptor must not use the daemon descriptor prefix, or the next DaemonManager::sync() orphan sweep removes it. */
    public function test_runner_descriptor_is_outside_daemon_namespace(): void
    {
        $nama = basename((new RunnerService)->unitPath());

        $this->assertStringNotContainsString(LaunchdServiceManager::LABEL_PREFIX, $nama);
        $this->assertStringNotContainsString(SystemdServiceManager::UNIT_PREFIX, $nama);
        $this->assertStringNotContainsString('_win-tasks', (new RunnerService)->unitPath());
    }

    /** The runner supervises every daemon; exiting with code 0 must not leave it dead. */
    public function test_runner_is_restarted_even_on_clean_exit(): void
    {
        $descriptor = (new RunnerService)->render();

        if (PHP_OS_FAMILY === 'Darwin') {
            $this->assertMatchesRegularExpression('/<key>KeepAlive<\/key>\s*<true\/>/', $descriptor);
            $this->assertStringNotContainsString('SuccessfulExit', $descriptor);
        } elseif (PHP_OS_FAMILY === 'Linux') {
            $this->assertStringContainsString('Restart=always', $descriptor);
        } else {
            $this->assertStringContainsString('drunnerd', $descriptor);
        }
    }

    /** The runner path is derived from base_path(), not written for one machine. */
    public function test_runner_plan_uses_this_installation_root(): void
    {
        $rencana = (new RunnerService)->plan();

        $this->assertSame(base_path(), $rencana['cwd']);
        $this->assertContains(base_path(), $rencana['program']);
        $this->assertStringStartsWith(storage_path('daemons/drunner'), $rencana['program'][0]);
    }

    /** The Octane server is derived from the OS, not .env; a mismatch with `--server=` makes `octane:reload` pick the wrong inspector. */
    public function test_octane_server_is_derived_from_os(): void
    {
        $this->assertSame(
            PHP_OS_FAMILY === 'Windows' ? 'roadrunner' : 'frankenphp',
            config('octane.server'),
        );

        $this->assertStringNotContainsString(
            'OCTANE_SERVER',
            (string) file_get_contents(config_path('octane.php')),
        );
    }

    /** The artifact installer only configures; a build step there would be slow and need network. */
    public function test_artifact_installer_builds_nothing(): void
    {
        $staging = sys_get_temp_dir().'/dlabsos-bundle-uji-'.getmypid();
        @mkdir($staging, 0755, true);

        try {
            (new CoreBundle($staging, fn () => null))->writeInstaller(5758);

            foreach (['install.sh', 'install.ps1'] as $berkas) {
                $isi = (string) file_get_contents($staging.'/'.$berkas);

                foreach (['composer install', 'composer update', 'npm install', 'npm ci', 'cargo build', 'go build'] as $terlarang) {
                    $this->assertStringNotContainsString($terlarang, $isi, "{$berkas} memuat langkah build: {$terlarang}");
                }
            }
        } finally {
            foreach (glob($staging.'/*') ?: [] as $f) {
                unlink($f);
            }
            @rmdir($staging);
        }
    }

    /** A standalone `[ ... ] && action` under `set -e` aborts the whole install silently when the test fails. */
    public function test_installer_avoids_forms_that_trip_set_e(): void
    {
        $staging = sys_get_temp_dir().'/dlabsos-sete-uji-'.getmypid();
        @mkdir($staging, 0755, true);

        try {
            (new CoreBundle($staging, fn () => null))->writeInstaller(5758);

            $isi = (string) file_get_contents($staging.'/install.sh');
            $this->assertStringContainsString('set -euo pipefail', $isi);

            foreach (preg_split('/\R/', $isi) ?: [] as $n => $baris) {
                $bersih = ltrim($baris);

                if ($bersih === '' || str_starts_with($bersih, '#')) {
                    continue;
                }

                $this->assertDoesNotMatchRegularExpression(
                    '/^\[ .*\] &&/',
                    $bersih,
                    'install.sh baris '.($n + 1).": `[ … ] && …` berdiri sendiri menjatuhkan pemasangan di bawah set -e. Pakai if.\n".$baris,
                );
            }
        } finally {
            foreach (glob($staging.'/*') ?: [] as $f) {
                unlink($f);
            }
            @rmdir($staging);
        }
    }

    /** The runtime shim must exist and be relative to itself; an embedded absolute path only works where the artifact was first unpacked. */
    public function test_runtime_shim_exists_and_embeds_no_absolute_path(): void
    {
        $staging = sys_get_temp_dir().'/dlabsos-shim-uji-'.getmypid();
        @mkdir($staging, 0755, true);

        try {
            (new CoreBundle($staging, fn () => null))->embedRuntime([
                'frankenphp' => null, 'node' => null, 'npmLib' => null, 'composer' => null,
            ]);

            // the shape differs per OS: Windows has no `sh`, so a POSIX shim there exists but never runs
            $windows = PHP_OS_FAMILY === 'Windows';
            $akhiran = $windows ? '.cmd' : '';
            $penanda = $windows ? '%~dp0' : '$AKAR';

            foreach (['php', 'composer', 'npm', 'npx'] as $shim) {
                $path = $staging.'/runtime/'.$shim.$akhiran;

                $this->assertFileExists($path);

                if (! $windows) {
                    $this->assertTrue(is_executable($path), "runtime/{$shim} is not executable.");
                }

                $isi = (string) file_get_contents($path);
                $this->assertStringContainsString($penanda, $isi);
                $this->assertStringNotContainsString($staging, $isi, "runtime/{$shim} menanam path mesin perakit.");
            }
        } finally {
            deleteTestDirectory($staging);
        }
    }

    /** The composer step uses `--no-scripts` and discovery is a separate step; composer derives `@php` from an empty PHP_BINARY under `frankenphp php-cli`. */
    public function test_composer_step_runs_no_scripts(): void
    {
        $cmd = array_column((new PluginLifecycle)->steps(), 'cmd');

        $composer = array_values(array_filter($cmd, fn (string $c) => str_starts_with($c, 'composer ')));
        $this->assertNotEmpty($composer);

        foreach ($composer as $c) {
            $this->assertStringContainsString('--no-scripts', $c);
        }

        $this->assertContains('php artisan package:discover', $cmd, 'Discovery is gone entirely after composer scripts are disabled.');
    }

    /** `env:init` fills every required key; an empty REVERB_* kills `reverb:start` silently. */
    public function test_env_init_fills_required_keys(): void
    {
        $path = sys_get_temp_dir().'/dlabsos-env-uji-'.getmypid();
        @unlink($path);

        try {
            $this->artisan('env:init', ['--port' => 15758, '--path' => $path])->assertExitCode(0);

            $isi = (string) file_get_contents($path);

            foreach (['REVERB_APP_ID', 'REVERB_APP_KEY', 'REVERB_APP_SECRET', 'AICHAT_MCP_TOKEN'] as $kunci) {
                $this->assertMatchesRegularExpression(
                    '/^'.$kunci.'=\S+$/m',
                    $isi,
                    "{$kunci} masih kosong sesudah env:init — instalasi baru akan menuntut pengisian tangan."
                );
            }

            $this->assertStringContainsString('APP_URL=http://127.0.0.1:15758', $isi);
        } finally {
            @unlink($path);
        }
    }

    /** `env:init` never overwrites configured values; new Reverb credentials or APP_KEY would silently break tabs and KeyVault envelopes. */
    public function test_env_init_does_not_overwrite_existing_values(): void
    {
        $path = sys_get_temp_dir().'/dlabsos-env-idem-'.getmypid();
        @unlink($path);

        try {
            $this->artisan('env:init', ['--port' => 5758, '--path' => $path])->assertExitCode(0);
            $sebelum = (string) file_get_contents($path);

            $this->artisan('env:init', ['--port' => 9999, '--path' => $path])->assertExitCode(0);
            $sesudah = (string) file_get_contents($path);

            $this->assertSame($sebelum, $sesudah, 'env:init changed an already configured .env.');
        } finally {
            @unlink($path);
        }
    }

    /** `echo.js` must not read configuration from `import.meta.env`; VITE_* values are baked at build time and never match the installing machine. */
    public function test_echo_does_not_read_config_at_build_time(): void
    {
        // comment lines are stripped first: the file explains the abandoned path and names the forbidden variables
        $echo = implode("\n", array_filter(
            preg_split('/\R/', (string) file_get_contents(resource_path('js/echo.js'))) ?: [],
            fn (string $baris) => ! str_starts_with(ltrim($baris), '//'),
        ));

        $this->assertStringNotContainsString('import.meta.env', $echo);
        $this->assertStringContainsString('__DLABS_BOOT__', $echo);
    }

    /** Real credentials in `.env.example` are blanked before shipping in the artifact. */
    public function test_real_credentials_are_not_in_artifact_env_example(): void
    {
        $staging = sys_get_temp_dir().'/dlabsos-env-rahasia-'.getmypid();
        @mkdir($staging, 0755, true);

        try {
            (new CoreBundle($staging, fn () => null))->copyTree();

            $contoh = (string) file_get_contents($staging.'/.env.example');

            $this->assertMatchesRegularExpression('/^UNSPLASH_ACCESS_KEY=\s*$/m', $contoh);
        } finally {
            deleteTestDirectory($staging);
        }
    }

    /** The HTTP unit must carry `--admin-port`; `octane:start --server=frankenphp` cannot derive it and the install would succeed but serve nothing. */
    public function test_http_dropin_carries_admin_port(): void
    {
        $staging = sys_get_temp_dir().'/dlabsos-adminport-uji-'.getmypid();
        @mkdir($staging.'/storage/daemons/drunner/units.d', 0755, true);

        try {
            (new CoreBundle($staging, fn () => null))->writeDropinSidecar(5758);

            $unit = json_decode(
                (string) file_get_contents($staging.'/storage/daemons/drunner/units.d/app-http.json'),
                true,
            );

            $argv = implode(' ', $unit['daemon']['program']);

            $this->assertStringContainsString('--admin-port=', $argv);
            $this->assertStringContainsString('--port=5758', $argv);
        } finally {
            deleteTestDirectory($staging);
        }
    }

    /** A Windows artifact must carry no POSIX traces and vice versa; the shim shape follows the target, not the assembling machine. */
    public function test_shim_shape_follows_target_not_assembling_machine(): void
    {
        $staging = sys_get_temp_dir().'/dlabsos-shim-win-'.getmypid();
        @mkdir($staging, 0755, true);

        try {
            $bundle = new CoreBundle($staging, fn () => null, BuildTarget::fromSpec('windows-amd64'));
            $bundle->embedRuntime(['frankenphp' => null, 'node' => null, 'npmLib' => null, 'composer' => null]);

            foreach (['php', 'composer', 'npm', 'npx'] as $nama) {
                $this->assertFileExists($staging."/runtime/{$nama}.cmd");
                $this->assertFileDoesNotExist($staging."/runtime/{$nama}");
            }

            $this->assertStringContainsString('%~dp0', (string) file_get_contents($staging.'/runtime/php.cmd'));
        } finally {
            deleteTestDirectory($staging);
        }
    }

    /** The artifact name states the target, not the assembling machine. */
    public function test_artifact_name_follows_target(): void
    {
        $this->assertSame(
            'dlabsos-core-1.2.3-windows-amd64',
            CoreBundle::artifactName('1.2.3', BuildTarget::fromSpec('windows-amd64')),
        );
    }

    /** The archive must open on a fresh OS: `tar` and `gzip` exist on all target OSes, `zstd` and `xz` on none. */
    public function test_archive_uses_formats_available_on_bare_os(): void
    {
        $induk = sys_get_temp_dir().'/dlabsos-arsip-uji-'.getmypid();
        $nama = 'dlabsos-core-uji-'.getmypid();
        $staging = $induk.'/'.$nama;

        @mkdir($staging, 0755, true);
        file_put_contents($staging.'/isi.txt', 'halo');

        try {
            $artefak = (new CoreBundle($staging, fn () => null))->archive($induk.'/keluar', $nama);

            $this->assertStringEndsWith('.tar.gz', $artefak);
            $this->assertFileExists($artefak);

            // a real gzip, not just named .gz: first two bytes are 1f 8b
            $this->assertSame("\x1f\x8b", file_get_contents($artefak, length: 2));
        } finally {
            deleteTestDirectory($induk);
        }
    }

    /** What gets pruned from the artifact need not be built first; the Python venv is discarded and building it can fail. `--slug=ai-chat` keeps the test off other daemons. */
    public function test_python_daemon_is_skipped_when_assembling(): void
    {
        $this->artisan('daemon:build', ['--slug' => ['ai-chat'], '--lewati-runtime' => ['python']])
            ->expectsOutputToContain('skipped (runtime python)')
            ->assertExitCode(0);
    }

    /** Symlinks never ship in the artifact; `public/storage` points at the assembling machine absolute path. The installer recreates it with `storage:link`. */
    public function test_symlinks_are_not_in_artifact(): void
    {
        $this->assertTrue(
            is_link(public_path('storage')),
            'public/storage is not a symlink on this machine, so this test loses its meaning.'
        );

        $staging = sys_get_temp_dir().'/dlabsos-symlink-uji-'.getmypid();
        @mkdir($staging, 0755, true);

        try {
            $bundle = new CoreBundle($staging, fn () => null);
            $bundle->copyTree();
            $bundle->writeInstaller(5758);

            $this->assertFileDoesNotExist($staging.'/public/storage');
            $this->assertStringContainsString(
                'storage:link',
                (string) file_get_contents($staging.'/install.sh'),
                'The symlink is dropped but the installer does not recreate it, leaving public storage unreachable.'
            );
        } finally {
            deleteTestDirectory($staging);
        }
    }

    /** The repo `units.d` dropins do not ship; an orphan unit calling a non-bundled package command would fail every minute. */
    public function test_repo_dropins_are_not_in_artifact(): void
    {
        $dropin = glob(base_path('daemons/drunner/units.d/*.json')) ?: [];
        $this->assertNotEmpty($dropin, 'No repo dropin found: this test loses its meaning; recheck the path.');

        $staging = sys_get_temp_dir().'/dlabsos-dropin-uji-'.getmypid();
        @mkdir($staging, 0755, true);

        try {
            (new CoreBundle($staging, fn () => null))->copyTree();

            $this->assertDirectoryDoesNotExist(
                $staging.'/daemons/drunner/units.d',
                'A repo dropin ships in the artifact: a unit whose plugin is missing would fail repeatedly on the user machine.'
            );
        } finally {
            deleteTestDirectory($staging);
        }
    }

    /** Build leftovers created in staging after the tree copy (`target/`, `.venv/`, `bootstrap/cache/*.php`) must be pruned. */
    public function test_build_leftovers_are_pruned_from_staging(): void
    {
        $staging = sys_get_temp_dir().'/dlabsos-pangkas-uji-'.getmypid();

        foreach ([
            'storage/daemons/ai-chat/.venv/bin',
            'daemons/p2p/target/release',
            'bootstrap/cache',
            'storage/daemons/p2p',
        ] as $dir) {
            @mkdir($staging.'/'.$dir, 0755, true);
        }

        file_put_contents($staging.'/storage/daemons/ai-chat/.venv/pyvenv.cfg', "home = {$staging}\n");
        file_put_contents($staging.'/daemons/p2p/target/release/besar.rlib', 'x');
        file_put_contents($staging.'/bootstrap/cache/packages.php', '<?php return [];');
        file_put_contents($staging.'/storage/daemons/p2p/p2pd', 'binary');

        try {
            $dibuang = (new CoreBundle($staging, fn () => null))->pruneBuildLeftovers();

            $this->assertDirectoryDoesNotExist($staging.'/storage/daemons/ai-chat/.venv');
            $this->assertDirectoryDoesNotExist($staging.'/daemons/p2p/target');
            $this->assertFileDoesNotExist($staging.'/bootstrap/cache/packages.php');
            $this->assertNotEmpty($dibuang);

            // only build leftovers are pruned; the daemon binary is the reason the artifact exists
            $this->assertFileExists($staging.'/storage/daemons/p2p/p2pd');
        } finally {
            deleteTestDirectory($staging);
        }
    }

    /** `runner:install` must run before `daemon:sync`; otherwise sync writes one descriptor per daemon and drunnerd refuses those slugs. */
    public function test_installer_installs_runner_before_syncing_daemons(): void
    {
        $staging = sys_get_temp_dir().'/dlabsos-urutan-uji-'.getmypid();
        @mkdir($staging, 0755, true);

        try {
            (new CoreBundle($staging, fn () => null))->writeInstaller(5758);

            foreach (['install.sh', 'install.ps1'] as $berkas) {
                // comment lines are stripped first: they explain the order and mention daemon:sync before runner:install
                $isi = implode("\n", array_filter(
                    preg_split('/\R/', (string) file_get_contents($staging.'/'.$berkas)) ?: [],
                    fn (string $baris) => ! str_starts_with(ltrim($baris), '#'),
                ));

                $runner = strpos($isi, 'runner:install');
                $sync = strpos($isi, 'daemon:sync');

                $this->assertNotFalse($runner, "{$berkas} does not install the runner at all.");
                $this->assertNotFalse($sync, "{$berkas} does not sync daemons at all.");
                $this->assertLessThan($sync, $runner, "{$berkas} menjalankan daemon:sync sebelum runner:install.");
            }
        } finally {
            foreach (glob($staging.'/*') ?: [] as $f) {
                unlink($f);
            }
            @rmdir($staging);
        }
    }

    /** The Laravel sidecar is declared as a runtime dropin inside the ARTIFACT, not the repo tree; a committed one would start a second Octane on a developer machine. */
    public function test_sidecar_dropin_is_not_in_repo_tree(): void
    {
        foreach (['app-http', 'app-queue', 'app-reverb', 'app-p2p-listen'] as $slug) {
            $this->assertFileDoesNotExist(
                base_path("daemons/drunner/units.d/{$slug}.json"),
                "Dropin {$slug} is in the repo tree: this machine drunnerd would run a second copy."
            );
        }
    }

    /** `core-self-update` filters itself via `"bundle": false`, not via the command rule: updates work through git and the artifact has no `.git`. */
    public function test_dropin_marked_bundle_false_is_excluded_even_if_command_exists(): void
    {
        $this->denganDropinDisalin(['update:apply', 'dmigrasi:vpn-jaga'], function (string $dir) {
            $this->assertFileDoesNotExist($dir.'/core-self-update.json');
            $this->assertFileExists(
                $dir.'/dmigrasi-vpn-jaga.json',
                'The filter at work is not the marker: both dropins vanished for another reason.'
            );
        });
    }

    /** A dropin calling a command of a non-bundled package is filtered because the command is absent from the artifact tree. */
    public function test_dropin_whose_command_is_missing_in_staging_is_filtered(): void
    {
        $this->denganDropinDisalin(['update:apply'], function (string $dir) {
            $this->assertFileDoesNotExist($dir.'/dmigrasi-vpn-jaga.json');
        });
    }

    /** A surviving dropin must use the artifact PHP; drunnerd `unit.RuntimePath` is a fixed Homebrew-style PATH with no `php`. */
    public function test_surviving_dropin_uses_artifact_php(): void
    {
        $this->denganDropinDisalin(['dmigrasi:vpn-jaga'], function (string $dir) {
            $unit = json_decode((string) file_get_contents($dir.'/dmigrasi-vpn-jaga.json'), true);

            $this->assertSame(
                ['{ROOT}/frankenphp', 'php-cli', '{ROOT}/artisan', 'dmigrasi:vpn-jaga'],
                $unit['daemon']['program'],
            );
            $this->assertArrayNotHasKey('bundle', $unit);
        });
    }

    /** The Windows target has no FrankenPHP; php.exe is called there. */
    public function test_windows_target_dropin_uses_php_exe(): void
    {
        $this->denganDropinDisalin(['dmigrasi:vpn-jaga'], function (string $dir) {
            $unit = json_decode((string) file_get_contents($dir.'/dmigrasi-vpn-jaga.json'), true);

            $this->assertSame(
                ['{ROOT}/runtime/php.exe', '{ROOT}/artisan', 'dmigrasi:vpn-jaga'],
                $unit['daemon']['program'],
            );
        }, BuildTarget::fromSpec('windows-amd64'));
    }

    /** The integrity checker must actually REJECT changed files; it is run as a real subprocess, not read. */
    public function test_integrity_checker_rejects_changed_files(): void
    {
        if (PHP_BINARY === '' || ! is_executable(PHP_BINARY)) {
            $this->markTestSkipped('No PHP interpreter that can be called as a subprocess.');
        }

        $staging = sys_get_temp_dir().'/dlabsos-keutuhan-uji-'.getmypid();
        @mkdir($staging.'/runtime', 0755, true);

        try {
            file_put_contents($staging.'/runtime/node', 'binary-palsu');
            (new CoreBundle($staging, fn () => null))->writeIntegrityChecker();

            file_put_contents($staging.'/MANIFEST.json', json_encode([
                'sha256' => ['runtime/node' => hash('sha256', 'binary-palsu')],
            ]));

            $skrip = $staging.'/runtime/periksa-keutuhan.php';

            $this->assertSame(0, $this->jalankanSkrip($skrip), 'An intact artifact was rejected.');

            file_put_contents($staging.'/runtime/node', 'binary-palsu-yang-diubah');
            $this->assertSame(1, $this->jalankanSkrip($skrip), 'A changed file passed the check.');

            unlink($staging.'/runtime/node');
            $this->assertSame(1, $this->jalankanSkrip($skrip), 'A missing file passed the check.');
        } finally {
            deleteTestDirectory($staging);
        }
    }

    private function jalankanSkrip(string $skrip): int
    {
        $proc = proc_open(
            [PHP_BINARY, $skrip],
            [1 => ['pipe', 'w'], 2 => ['pipe', 'w']],
            $pipes,
        );

        foreach ($pipes as $pipe) {
            stream_get_contents($pipe);
            fclose($pipe);
        }

        return proc_close($proc);
    }

    /** An artifact without a Python wheel must state its limit: the Python daemon then needs network at `daemon:sync`. */
    public function test_assembler_without_pip_notes_python_daemon_needs_network(): void
    {
        $staging = sys_get_temp_dir().'/dlabsos-pywheel-uji-'.getmypid();
        @mkdir($staging, 0755, true);

        try {
            $bundle = new CoreBundle($staging, fn () => null);
            $bundle->copyTree();
            $bundle->embedPythonWheels(null);

            $this->assertDirectoryDoesNotExist($staging.'/runtime/pywheels');
            $this->assertNotEmpty(
                array_filter($bundle->notes(), fn (string $c) => str_contains($c, 'need the network')),
                'An artifact without a Python wheel does not state its limit at all.'
            );
        } finally {
            deleteTestDirectory($staging);
        }
    }

    /** Copying dropins must clear the discovery cache created by its own boot, which runs after the build-leftover prune. */
    public function test_dropin_copy_clears_bootstrap_cache(): void
    {
        $this->denganDropinDisalin(['dmigrasi:vpn-jaga'], function (string $dir) {
            $this->assertSame(
                [],
                glob(dirname($dir, 4).'/bootstrap/cache/*.php') ?: [],
                'Cache discovery mesin perakit ikut ke artefak.'
            );
        }, siapkan: function (string $staging) {
            @mkdir($staging.'/bootstrap/cache', 0755, true);
            file_put_contents($staging.'/bootstrap/cache/packages.php', '<?php return [];');
        });
    }

    /** mtime must survive the tree copy; cargo decides recompilation from mtime. */
    public function test_mtime_survives_tree_copy(): void
    {
        $staging = sys_get_temp_dir().'/dlabsos-mtime-uji-'.getmypid();
        @mkdir($staging, 0755, true);

        try {
            (new CoreBundle($staging, fn () => null))->copyTree();

            $sumber = base_path('artisan');
            $salinan = $staging.'/artisan';

            $this->assertFileExists($salinan);
            $this->assertSame(
                filemtime($sumber),
                filemtime($salinan),
                'mtime was not copied: the cargo compile cache would never hit.'
            );
        } finally {
            deleteTestDirectory($staging);
        }
    }

    /** The compile cache key changes when the target changes; the folder name guards it, not cargo. */
    public function test_daemon_cache_key_differs_per_target_and_rustc(): void
    {
        $linux = new CoreBundle('/tmp/x', fn () => null, BuildTarget::fromSpec('linux-amd64'));
        $windows = new CoreBundle('/tmp/x', fn () => null, BuildTarget::fromSpec('windows-amd64'));

        $this->assertNotSame(
            $linux->daemonCacheKey('rustc 1.89.0'),
            $windows->daemonCacheKey('rustc 1.89.0'),
        );

        $this->assertNotSame(
            $linux->daemonCacheKey('rustc 1.89.0'),
            $linux->daemonCacheKey('rustc 1.90.0'),
        );

        $this->assertStringStartsWith('linux-amd64-', $linux->daemonCacheKey('rustc 1.89.0'));
    }

    /**
     * Run `salinDropinRepo()` with a faked staging command list.
     *
     * @param  list<string>  $perintah  what staging `artisan list --raw` would report
     */
    private function denganDropinDisalin(array $perintah, callable $periksa, ?BuildTarget $sasaran = null, ?callable $siapkan = null): void
    {
        if (PHP_BINARY === '' || ! is_executable(PHP_BINARY)) {
            $this->markTestSkipped('No PHP interpreter that can be called as a subprocess.');
        }

        $staging = sys_get_temp_dir().'/dlabsos-dropin-layak-'.getmypid();
        @mkdir($staging, 0755, true);

        $stub = $staging.'/artisan-palsu.php';
        file_put_contents($stub, '<?php echo '.var_export(implode("\n", $perintah)."\n", true).';');

        if ($siapkan) {
            $siapkan($staging);
        }

        try {
            (new CoreBundle($staging, fn () => null, $sasaran))->copyDropinRepo([PHP_BINARY, $stub]);

            $periksa($staging.'/storage/daemons/drunner/units.d');
        } finally {
            deleteTestDirectory($staging);
        }
    }
}
