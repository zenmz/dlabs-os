<?php

namespace Tests\Feature;

use App\Support\CoreBundle;
use App\Support\Daemon\BuildTarget;
use App\Support\Daemon\LaunchdServiceManager;
use App\Support\Daemon\RunnerService;
use App\Support\Daemon\SystemdServiceManager;
use App\Support\PluginLifecycle;
use Tests\TestCase;

/**
 * Penjaga jalur rilis native — artefak yang dibangun `core:bundle` dan pendaftaran
 * runner yang dipakai installer-nya. Yang diuji di sini semuanya kelas cacat senyap:
 * masing-masing menghasilkan artefak atau instalasi yang terlihat benar dan gagal
 * di mesin orang lain.
 */
class CoreBundleTest extends TestCase
{
    /**
     * Perakitan tak boleh menulis di pohon kerja. Jalur image memangkas paket non-core
     * dengan MENGHAPUS folder; sejak ADR-044 paket non-bawaan tak tercatat core mana pun,
     * jadi satu perakitan yang salah arah menghapus pekerjaan yang tak ada di git.
     */
    public function test_staging_di_dalam_pohon_kerja_ditolak(): void
    {
        $this->artisan('core:bundle', ['--staging' => base_path('storage/app/staging-uji')])
            ->expectsOutputToContain('Staging directory is inside the working tree')
            ->assertExitCode(1);
    }

    /** Path yang menyamar lewat `..` harus ikut ditolak, bukan cuma yang ditulis polos. */
    public function test_staging_yang_menyamar_lewat_dotdot_juga_ditolak(): void
    {
        $this->artisan('core:bundle', ['--staging' => base_path('storage/../storage/app/staging-uji')])
            ->expectsOutputToContain('Staging directory is inside the working tree')
            ->assertExitCode(1);
    }

    public function test_target_diturunkan_dari_mesin_bukan_dari_opsi(): void
    {
        $host = CoreBundle::host();

        $this->assertContains($host['os'], ['darwin', 'linux', 'windows']);
        $this->assertNotSame('', $host['arch']);
        $this->assertStringContainsString(
            $host['os'].'-'.$host['arch'],
            CoreBundle::namaArtefak('1.2.3'),
        );
    }

    /**
     * Descriptor runner TIDAK boleh memakai prefix descriptor daemon.
     *
     * Ketiga ServiceManager menurunkan installedSlugs() dari prefix-nya, dan orphan
     * sweep di DaemonManager::sync() melepas tiap slug yang tak ada di discover().
     * Runner sengaja tak pernah ada di discover() — ia tak punya blok "daemon" supaya
     * tak mengawasi dirinya sendiri — jadi prefix yang sama berarti sync() berikutnya
     * mencabut pengawas seluruh mesin dan melaporkannya sebagai "orphan → dilepas".
     */
    public function test_descriptor_runner_di_luar_namespace_daemon(): void
    {
        $nama = basename((new RunnerService)->unitPath());

        $this->assertStringNotContainsString(LaunchdServiceManager::LABEL_PREFIX, $nama);
        $this->assertStringNotContainsString(SystemdServiceManager::UNIT_PREFIX, $nama);
        $this->assertStringNotContainsString('_win-tasks', (new RunnerService)->unitPath());
    }

    /** Runner mengawasi SELURUH daemon; keluar dengan kode 0 tak boleh membuatnya tinggal mati. */
    public function test_runner_dibangkitkan_ulang_walau_keluar_bersih(): void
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

    /** Path runner diturunkan dari base_path(), bukan ditulis untuk satu mesin. */
    public function test_rencana_runner_memakai_akar_instalasi_ini(): void
    {
        $rencana = (new RunnerService)->rencana();

        $this->assertSame(base_path(), $rencana['cwd']);
        $this->assertContains(base_path(), $rencana['program']);
        $this->assertStringStartsWith(storage_path('daemons/drunner'), $rencana['program'][0]);
    }

    /**
     * Server Octane diturunkan dari OS, bukan dari .env. Penyimpangan antara flag
     * `--server=` saat menyalakan dan nilai config ini membuat `octane:reload` memilih
     * inspector yang salah — worker tak dimuat ulang dan halaman jadi putih.
     */
    public function test_server_octane_diturunkan_dari_os(): void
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

    /**
     * Installer artefak hanya mengonfigurasi. Satu langkah build yang menyelinap ke sana
     * mengembalikan seluruh ongkos yang artefak ini ada untuk menghapus — dan ia tak akan
     * gagal, cuma lambat dan menuntut jaringan di mesin yang mungkin tak punya.
     */
    public function test_installer_artefak_tak_membangun_apa_pun(): void
    {
        $staging = sys_get_temp_dir().'/dlabsos-bundle-uji-'.getmypid();
        @mkdir($staging, 0755, true);

        try {
            (new CoreBundle($staging, fn () => null))->tulisInstaller(5758);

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

    /**
     * `install.sh` berjalan di bawah `set -e`, dan di sana `[ … ] && aksi` sebagai
     * pernyataan berdiri sendiri adalah jebakan: begitu tesnya gagal, status list-nya 1
     * dan SELURUH pemasangan berhenti di situ — tanpa pesan, di tengah jalan.
     *
     * Yang membuatnya berbahaya: bentuk itu benar selama tesnya kebetulan lulus, jadi ia
     * lolos tiap pengujian yang jalurnya bahagia. Dua kali bentuk ini sudah menyelinap ke
     * script ini — sekali di deteksi variabel opsional, sekali di loop tunggu runner.
     */
    public function test_installer_tak_memakai_bentuk_yang_menjatuhkan_set_e(): void
    {
        $staging = sys_get_temp_dir().'/dlabsos-sete-uji-'.getmypid();
        @mkdir($staging, 0755, true);

        try {
            (new CoreBundle($staging, fn () => null))->tulisInstaller(5758);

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

    /**
     * Shim runtime harus ada dan harus relatif terhadap dirinya sendiri.
     *
     * `PluginLifecycle::steps()` memanggil `composer`, `npm`, dan `php` sebagai perintah
     * telanjang lewat PATH. Instalasi hasil bundle sengaja tak punya satu pun dari sistem,
     * jadi tanpa shim ini tiap pemasangan paket gagal di langkah pertama. Path absolut yang
     * tertanam akan membuatnya benar hanya di direktori tempat artefak kebetulan dibongkar
     * pertama kali.
     */
    public function test_shim_runtime_ada_dan_tak_menanam_path_absolut(): void
    {
        $staging = sys_get_temp_dir().'/dlabsos-shim-uji-'.getmypid();
        @mkdir($staging, 0755, true);

        try {
            (new CoreBundle($staging, fn () => null))->tanamRuntime([
                'frankenphp' => null, 'node' => null, 'npmLib' => null, 'composer' => null,
            ]);

            // Bentuknya berbeda per OS dan itu memang keharusan: Windows tak punya `sh`,
            // jadi shim POSIX di sana adalah berkas yang ADA tapi tak pernah bisa dijalankan.
            $windows = PHP_OS_FAMILY === 'Windows';
            $akhiran = $windows ? '.cmd' : '';
            $penanda = $windows ? '%~dp0' : '$AKAR';

            foreach (['php', 'composer', 'npm', 'npx'] as $shim) {
                $path = $staging.'/runtime/'.$shim.$akhiran;

                $this->assertFileExists($path);

                if (! $windows) {
                    $this->assertTrue(is_executable($path), "runtime/{$shim} tak bisa dieksekusi.");
                }

                $isi = (string) file_get_contents($path);
                $this->assertStringContainsString($penanda, $isi);
                $this->assertStringNotContainsString($staging, $isi, "runtime/{$shim} menanam path mesin perakit.");
            }
        } finally {
            hapusFolderTes($staging);
        }
    }

    /**
     * Langkah composer memakai `--no-scripts`, dan discovery jadi langkah tersendiri.
     *
     * Script post-autoload-dump composer adalah `@php artisan package:discover`, dan
     * composer menurunkan `@php` dari `PHP_BINARY` — yang KOSONG saat PHP berjalan di bawah
     * `frankenphp php-cli`, yaitu di tiap instalasi hasil bundle. Composer lalu menyusun
     * perintah cacat dan seluruh pemasangan paket gagal di langkah pertama.
     */
    public function test_langkah_composer_tak_menjalankan_script(): void
    {
        $cmd = array_column((new PluginLifecycle)->steps(), 'cmd');

        $composer = array_values(array_filter($cmd, fn (string $c) => str_starts_with($c, 'composer ')));
        $this->assertNotEmpty($composer);

        foreach ($composer as $c) {
            $this->assertStringContainsString('--no-scripts', $c);
        }

        $this->assertContains('php artisan package:discover', $cmd, 'Discovery hilang sama sekali sesudah script composer dimatikan.');
    }

    /**
     * `env:init` mengisi tiap kunci yang wajib ada di instalasi baru — itu yang membuat
     * pemasangan tak bertanya apa pun. REVERB_* kosong membuat `reverb:start` mati, dan
     * matinya tak terbaca sebagai galat pemasangan.
     */
    public function test_env_init_mengisi_kunci_wajib(): void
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

    /**
     * `env:init` TIDAK pernah menimpa nilai yang sudah dikonfigurasi.
     *
     * Installer boleh dijalankan ulang di instalasi yang hidup. Kredensial Reverb baru
     * memutus tiap tab yang sedang tersambung, dan APP_KEY baru membuat tiap envelope
     * KeyVault tak bisa dibuka lagi — keduanya tanpa satu pesan galat pun.
     */
    public function test_env_init_tak_menimpa_nilai_yang_sudah_ada(): void
    {
        $path = sys_get_temp_dir().'/dlabsos-env-idem-'.getmypid();
        @unlink($path);

        try {
            $this->artisan('env:init', ['--port' => 5758, '--path' => $path])->assertExitCode(0);
            $sebelum = (string) file_get_contents($path);

            $this->artisan('env:init', ['--port' => 9999, '--path' => $path])->assertExitCode(0);
            $sesudah = (string) file_get_contents($path);

            $this->assertSame($sebelum, $sesudah, 'env:init mengubah .env yang sudah terkonfigurasi.');
        } finally {
            @unlink($path);
        }
    }

    /**
     * `echo.js` tak boleh lagi membaca konfigurasi dari `import.meta.env`.
     *
     * Nilai VITE_* dipanggang ke bundle saat `npm run build`. Instalasi hasil bundle memakai
     * aset yang dibangun di mesin perakit sementara kredensial Reverb-nya digenerate di mesin
     * pemakai saat pasang — yang dipanggang tak akan pernah cocok, dan gejalanya bukan galat
     * melainkan sinkronisasi antar-tab yang diam-diam tak pernah nyambung.
     *
     * Isi payload-nya sendiri diuji di Tests\Feature\Workspace\BootPayloadTest.
     */
    public function test_echo_tak_membaca_konfigurasi_saat_build(): void
    {
        // Baris komentar dibuang dulu: berkas itu MENJELASKAN kenapa jalur lama ditinggalkan,
        // dan penjelasannya menyebut nama variabel yang dilarang. Yang diuji apa yang
        // dieksekusi, bukan apa yang ditulis tentangnya.
        $echo = implode("\n", array_filter(
            preg_split('/\R/', (string) file_get_contents(resource_path('js/echo.js'))) ?: [],
            fn (string $baris) => ! str_starts_with(ltrim($baris), '//'),
        ));

        $this->assertStringNotContainsString('import.meta.env', $echo);
        $this->assertStringContainsString('__DLABS_BOOT__', $echo);
    }

    /**
     * Kredensial nyata di `.env.example` dikosongkan sebelum ikut artefak.
     *
     * Di repo, access key Unsplash yang berlaku itu satu hal. Di artefak rilis ia jadi
     * kredensial yang ikut ke tiap mesin yang memasang DLabsOS, dan tak ada yang akan
     * mencabutnya kembali.
     */
    public function test_kredensial_nyata_tak_ikut_env_example_artefak(): void
    {
        $staging = sys_get_temp_dir().'/dlabsos-env-rahasia-'.getmypid();
        @mkdir($staging, 0755, true);

        try {
            (new CoreBundle($staging, fn () => null))->salinPohon();

            $contoh = (string) file_get_contents($staging.'/.env.example');

            $this->assertMatchesRegularExpression('/^UNSPLASH_ACCESS_KEY=\s*$/m', $contoh);
        } finally {
            hapusFolderTes($staging);
        }
    }

    /**
     * Unit HTTP harus membawa `--admin-port`.
     *
     * `octane:start --server=frankenphp` tak bisa menurunkannya sendiri dan keluar dengan
     * "Unable to determine admin port". Yang membuatnya berbahaya: ia SATU-SATUNYA unit yang
     * menyajikan HTTP, jadi pemasangan tetap melaporkan sukses dan instalasinya diam saja —
     * gejalanya "tak bisa dibuka", bukan pesan galat. Jalur container sudah menyertakannya
     * (`.deploy/docker/supervisord.conf`); dropin ini sempat tidak.
     */
    public function test_dropin_http_membawa_admin_port(): void
    {
        $staging = sys_get_temp_dir().'/dlabsos-adminport-uji-'.getmypid();
        @mkdir($staging.'/storage/daemons/drunner/units.d', 0755, true);

        try {
            (new CoreBundle($staging, fn () => null))->tulisDropinSidecar(5758);

            $unit = json_decode(
                (string) file_get_contents($staging.'/storage/daemons/drunner/units.d/app-http.json'),
                true,
            );

            $argv = implode(' ', $unit['daemon']['program']);

            $this->assertStringContainsString('--admin-port=', $argv);
            $this->assertStringContainsString('--port=5758', $argv);
        } finally {
            hapusFolderTes($staging);
        }
    }

    /**
     * Artefak Windows tak boleh membawa jejak POSIX, dan sebaliknya.
     *
     * Shim `sh` di artefak Windows adalah berkas yang ADA tapi tak pernah bisa dijalankan —
     * `PluginLifecycle` akan melaporkan "composer tak ditemukan" di instalasi yang justru
     * membawanya. Yang menentukan bentuknya SASARAN, bukan mesin perakit; sebelum ini
     * `tulisShim()` memilih dari `PHP_OS_FAMILY` dan karena itu selalu salah saat merakit
     * lintas-OS.
     */
    public function test_bentuk_shim_mengikuti_sasaran_bukan_mesin_perakit(): void
    {
        $staging = sys_get_temp_dir().'/dlabsos-shim-win-'.getmypid();
        @mkdir($staging, 0755, true);

        try {
            $bundle = new CoreBundle($staging, fn () => null, BuildTarget::dari('windows-amd64'));
            $bundle->tanamRuntime(['frankenphp' => null, 'node' => null, 'npmLib' => null, 'composer' => null]);

            foreach (['php', 'composer', 'npm', 'npx'] as $nama) {
                $this->assertFileExists($staging."/runtime/{$nama}.cmd");
                $this->assertFileDoesNotExist($staging."/runtime/{$nama}");
            }

            $this->assertStringContainsString('%~dp0', (string) file_get_contents($staging.'/runtime/php.cmd'));
        } finally {
            hapusFolderTes($staging);
        }
    }

    /** Nama artefak menyebut SASARAN, bukan mesin yang merakitnya. */
    public function test_nama_artefak_mengikuti_sasaran(): void
    {
        $this->assertSame(
            'dlabsos-core-1.2.3-windows-amd64',
            CoreBundle::namaArtefak('1.2.3', BuildTarget::dari('windows-amd64')),
        );
    }

    /**
     * Arsip harus bisa dibuka OS yang baru dipasang, tanpa memasang apa pun dulu.
     *
     * Diukur di lima OS target (Debian 11, Ubuntu 20.04, Ubuntu 24.04, Rocky 9, Alpine):
     * `tar` dan `gzip` ada di kelimanya, `zstd` dan `xz` TIDAK ADA di satu pun. Artefak
     * ber-zstd menuntut pemakainya memasang alat lebih dulu — yaitu menuntut internet,
     * persis hal yang artefak ini ada untuk menghapus. Kegagalannya pun terjadi di langkah
     * PERTAMA, sebelum satu baris installer sempat jalan.
     */
    public function test_arsip_memakai_format_yang_ada_di_os_polos(): void
    {
        $induk = sys_get_temp_dir().'/dlabsos-arsip-uji-'.getmypid();
        $nama = 'dlabsos-core-uji-'.getmypid();
        $staging = $induk.'/'.$nama;

        @mkdir($staging, 0755, true);
        file_put_contents($staging.'/isi.txt', 'halo');

        try {
            $artefak = (new CoreBundle($staging, fn () => null))->arsipkan($induk.'/keluar', $nama);

            $this->assertStringEndsWith('.tar.gz', $artefak);
            $this->assertFileExists($artefak);

            // gzip sungguhan, bukan sekadar bernama .gz: dua byte pertamanya 1f 8b.
            $this->assertSame("\x1f\x8b", file_get_contents($artefak, length: 2));
        } finally {
            hapusFolderTes($induk);
        }
    }

    /**
     * Yang dipangkas dari artefak tak perlu dibangun lebih dulu.
     *
     * venv Python tak bisa direlokasi, jadi ia selalu dibuang dari artefak. Membangunnya
     * saat merakit karena itu pekerjaan yang hasilnya langsung dihapus — dan lebih buruk,
     * ia BISA GAGAL: image bundler berbasis bullseye membawa Python 3.9 sementara
     * `claude-agent-sdk` menuntut yang lebih baru, sehingga seluruh perakitan berhenti
     * karena artefak yang memang tak akan ikut.
     *
     * `--slug=ai-chat` dipakai supaya uji ini tak pernah menyentuh daemon lain di mesin ini.
     */
    public function test_daemon_python_dilewati_saat_merakit(): void
    {
        $this->artisan('daemon:build', ['--slug' => ['ai-chat'], '--lewati-runtime' => ['python']])
            ->expectsOutputToContain('skipped (runtime python)')
            ->assertExitCode(0);
    }

    /**
     * Symlink tak pernah ikut artefak.
     *
     * `public/storage` menunjuk path ABSOLUT mesin perakit (dibuat `storage:link`).
     * Menyalinnya berarti mengikuti tautan ke tempat yang tak ada di mesin lain: di
     * container dengan pohon kerja di-mount, penyalinannya gagal terang-terangan; di mesin
     * yang kebetulan punya path yang sama, ia justru berhasil menyalin isi yang salah.
     * Installer membuatnya ulang dengan `storage:link`.
     */
    public function test_symlink_tak_ikut_artefak(): void
    {
        $this->assertTrue(
            is_link(public_path('storage')),
            'public/storage bukan symlink di mesin ini — uji ini kehilangan maknanya.'
        );

        $staging = sys_get_temp_dir().'/dlabsos-symlink-uji-'.getmypid();
        @mkdir($staging, 0755, true);

        try {
            $bundle = new CoreBundle($staging, fn () => null);
            $bundle->salinPohon();
            $bundle->tulisInstaller(5758);

            $this->assertFileDoesNotExist($staging.'/public/storage');
            $this->assertStringContainsString(
                'storage:link',
                (string) file_get_contents($staging.'/install.sh'),
                'Symlink dibuang tapi installer tak membuatnya ulang — storage publik jadi tak terjangkau.'
            );
        } finally {
            hapusFolderTes($staging);
        }
    }

    /**
     * Dropin `units.d` milik repo tak ikut artefak.
     *
     * Isinya tak dijamin punya pasangan di sana: satu unit memanggil
     * `php artisan dmigrasi:vpn-jaga`, sementara DMigrasi bukan paket bawaan dan karena
     * itu tersaring keluar. Unit yatim seperti itu bukan unit yang diam — yang ini
     * oneshot bercron, jadi ia gagal tiap menit selamanya di mesin pemakai.
     */
    public function test_dropin_repo_tak_ikut_artefak(): void
    {
        $dropin = glob(base_path('daemons/drunner/units.d/*.json')) ?: [];
        $this->assertNotEmpty($dropin, 'Tak ada dropin repo — uji ini kehilangan maknanya; periksa lagi jalurnya.');

        $staging = sys_get_temp_dir().'/dlabsos-dropin-uji-'.getmypid();
        @mkdir($staging, 0755, true);

        try {
            (new CoreBundle($staging, fn () => null))->salinPohon();

            $this->assertDirectoryDoesNotExist(
                $staging.'/daemons/drunner/units.d',
                'Dropin repo ikut ke artefak — unit yang plugin-nya tak terbawa akan gagal berulang di mesin pemakai.'
            );
        } finally {
            hapusFolderTes($staging);
        }
    }

    /**
     * Sisa build yang lahir di staging SESUDAH pohon disalin harus dipangkas.
     *
     * Daftar kecuali penyalinan tak bisa menangkapnya — `target/`, `.venv/`, dan
     * `bootstrap/cache/*.php` belum ada saat pohon disalin, ketiganya dibuat langkah
     * build yang berjalan sesudahnya. Yang lolos bukan cuma besar: venv memuat path
     * absolut mesin perakit, dan cache discovery bisa basi terhadap paket yang
     * benar-benar ada di artefak. Keduanya gagal tanpa galat pemasangan.
     */
    public function test_sisa_build_dipangkas_dari_staging(): void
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
            $dibuang = (new CoreBundle($staging, fn () => null))->pangkasSisaBuild();

            $this->assertDirectoryDoesNotExist($staging.'/storage/daemons/ai-chat/.venv');
            $this->assertDirectoryDoesNotExist($staging.'/daemons/p2p/target');
            $this->assertFileDoesNotExist($staging.'/bootstrap/cache/packages.php');
            $this->assertNotEmpty($dibuang);

            // Yang dipangkas hanya sisa build — binary daemon justru alasan artefak ini ada.
            $this->assertFileExists($staging.'/storage/daemons/p2p/p2pd');
        } finally {
            hapusFolderTes($staging);
        }
    }

    /**
     * `runner:install` WAJIB sebelum `daemon:sync`.
     *
     * `daemon:sync` yang berjalan saat runner belum hidup menyimpulkan mesin ini tak
     * punya runner (tak ada token), lalu menulis satu descriptor per daemon. Sesudah itu
     * drunnerd menolak menjalankan slug-slug itu — selamanya, sampai `drunnerd ambil-alih`
     * dijalankan tangan — karena descriptor yang masih ada berarti launchd bisa menyalakan
     * salinan kedua di login berikutnya. Urutan terbalik tak menghasilkan satu galat pun:
     * pemasangan tampak sukses dan daemonnya tak pernah menyala.
     */
    public function test_installer_memasang_runner_sebelum_menyinkronkan_daemon(): void
    {
        $staging = sys_get_temp_dir().'/dlabsos-urutan-uji-'.getmypid();
        @mkdir($staging, 0755, true);

        try {
            (new CoreBundle($staging, fn () => null))->tulisInstaller(5758);

            foreach (['install.sh', 'install.ps1'] as $berkas) {
                // Baris komentar dibuang lebih dulu: keduanya MENJELASKAN urutan ini, dan
                // penjelasannya menyebut daemon:sync sebelum runner:install. Yang diuji di
                // sini apa yang dieksekusi, bukan apa yang ditulis tentangnya.
                $isi = implode("\n", array_filter(
                    preg_split('/\R/', (string) file_get_contents($staging.'/'.$berkas)) ?: [],
                    fn (string $baris) => ! str_starts_with(ltrim($baris), '#'),
                ));

                $runner = strpos($isi, 'runner:install');
                $sync = strpos($isi, 'daemon:sync');

                $this->assertNotFalse($runner, "{$berkas} tak memasang runner sama sekali.");
                $this->assertNotFalse($sync, "{$berkas} tak menyinkronkan daemon sama sekali.");
                $this->assertLessThan($sync, $runner, "{$berkas} menjalankan daemon:sync sebelum runner:install.");
            }
        } finally {
            foreach (glob($staging.'/*') ?: [] as $f) {
                unlink($f);
            }
            @rmdir($staging);
        }
    }

    /**
     * Sidecar Laravel dideklarasikan sebagai dropin runtime di dalam ARTEFAK, bukan di
     * pohon repo: dropin yang di-commit akan ditemukan drunnerd mesin pengembang dan
     * menyalakan Octane kedua di samping yang dijalankan launchd — dua proses berebut
     * satu port, tanpa satu galat pun.
     */
    public function test_dropin_sidecar_tak_ada_di_pohon_repo(): void
    {
        foreach (['app-http', 'app-queue', 'app-reverb', 'app-p2p-listen'] as $slug) {
            $this->assertFileDoesNotExist(
                base_path("daemons/drunner/units.d/{$slug}.json"),
                "Dropin {$slug} ada di pohon repo — drunnerd mesin ini akan menjalankan salinan kedua."
            );
        }
    }

    /**
     * `core-self-update` menyaring DIRINYA lewat `"bundle": false`, bukan lewat aturan
     * perintah — buktinya: ia tetap keluar dari artefak meski `update:apply` ADA di daftar
     * perintah staging. Yang dijaga di sini keputusan ADR-054: pembaruan bekerja lewat git,
     * artefak tak membawa `.git`, jadi unit itu cron tanpa pegangan di mesin pemakai.
     */
    public function test_dropin_bertanda_bundle_false_tak_ikut_meski_perintahnya_ada(): void
    {
        $this->denganDropinDisalin(['update:apply', 'dmigrasi:vpn-jaga'], function (string $dir) {
            $this->assertFileDoesNotExist($dir.'/core-self-update.json');
            $this->assertFileExists(
                $dir.'/dmigrasi-vpn-jaga.json',
                'Penyaring yang bekerja bukan penandanya — kedua dropin hilang karena sebab lain.'
            );
        });
    }

    /**
     * Dropin yang memanggil perintah milik paket non-bawaan tersaring karena perintahnya tak
     * ada di pohon artefak. Yang lolos bukan unit yang mati diam: `dmigrasi-vpn-jaga` oneshot
     * bercron tiap menit, jadi ia gagal tiap menit selamanya di mesin pemakai.
     */
    public function test_dropin_yang_perintahnya_tak_ada_di_staging_tersaring(): void
    {
        $this->denganDropinDisalin(['update:apply'], function (string $dir) {
            $this->assertFileDoesNotExist($dir.'/dmigrasi-vpn-jaga.json');
        });
    }

    /**
     * Dropin yang lolos WAJIB keluar dengan PHP milik artefak. `unit.RuntimePath` drunnerd
     * adalah PATH tetap bergaya Homebrew, dan instalasi hasil bundle tak punya `php` di
     * sana — dropin ber-`php` telanjang gagal spawn, bukan menghasilkan galat pemasangan.
     */
    public function test_dropin_yang_lolos_memakai_php_artefak(): void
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

    /** Sasaran Windows tak punya FrankenPHP (ADR-049) — php.exe yang dipanggil di sana. */
    public function test_dropin_sasaran_windows_memakai_php_exe(): void
    {
        $this->denganDropinDisalin(['dmigrasi:vpn-jaga'], function (string $dir) {
            $unit = json_decode((string) file_get_contents($dir.'/dmigrasi-vpn-jaga.json'), true);

            $this->assertSame(
                ['{ROOT}/runtime/php.exe', '{ROOT}/artisan', 'dmigrasi:vpn-jaga'],
                $unit['daemon']['program'],
            );
        }, BuildTarget::dari('windows-amd64'));
    }

    /**
     * Pemeriksa keutuhan artefak harus benar-benar MENOLAK berkas yang berubah.
     *
     * Dijalankan sungguhan sebagai subproses, bukan dibaca: skrip yang exit 0 apa pun
     * isinya adalah langkah pemasangan yang terlihat menjaga sesuatu dan tidak menjaga
     * apa-apa — kelas cacat yang lebih buruk daripada tak punya pemeriksa sama sekali.
     */
    public function test_pemeriksa_keutuhan_menolak_berkas_yang_berubah(): void
    {
        if (PHP_BINARY === '' || ! is_executable(PHP_BINARY)) {
            $this->markTestSkipped('Tak ada penafsir PHP yang bisa dipanggil sebagai subproses.');
        }

        $staging = sys_get_temp_dir().'/dlabsos-keutuhan-uji-'.getmypid();
        @mkdir($staging.'/runtime', 0755, true);

        try {
            file_put_contents($staging.'/runtime/node', 'binary-palsu');
            (new CoreBundle($staging, fn () => null))->tulisPemeriksaKeutuhan();

            file_put_contents($staging.'/MANIFEST.json', json_encode([
                'sha256' => ['runtime/node' => hash('sha256', 'binary-palsu')],
            ]));

            $skrip = $staging.'/runtime/periksa-keutuhan.php';

            $this->assertSame(0, $this->jalankanSkrip($skrip), 'Artefak yang utuh ditolak.');

            file_put_contents($staging.'/runtime/node', 'binary-palsu-yang-diubah');
            $this->assertSame(1, $this->jalankanSkrip($skrip), 'Berkas yang berubah lolos pemeriksaan.');

            unlink($staging.'/runtime/node');
            $this->assertSame(1, $this->jalankanSkrip($skrip), 'Berkas yang hilang lolos pemeriksaan.');
        } finally {
            hapusFolderTes($staging);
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

    /**
     * Artefak tanpa wheel Python harus MENGATAKAN batasnya.
     *
     * Daemon Python di artefak tanpa wheel tetap terpasang — ia cuma menuntut jaringan saat
     * `daemon:sync`. Yang tak boleh adalah kekurangan itu tak terbaca di mana pun: aichatd
     * nonaktif bawaan, jadi tanpa catatan ini kekurangannya baru terasa saat seseorang
     * menyalakannya di mesin tanpa jaringan.
     */
    public function test_perakit_tanpa_pip_mencatat_daemon_python_butuh_jaringan(): void
    {
        $staging = sys_get_temp_dir().'/dlabsos-pywheel-uji-'.getmypid();
        @mkdir($staging, 0755, true);

        try {
            $bundle = new CoreBundle($staging, fn () => null);
            $bundle->salinPohon();
            $bundle->tanamWheelPython(null);

            $this->assertDirectoryDoesNotExist($staging.'/runtime/pywheels');
            $this->assertNotEmpty(
                array_filter($bundle->catatan(), fn (string $c) => str_contains($c, 'need the network')),
                'Artefak tanpa wheel Python tak menyebut batasnya sama sekali.'
            );
        } finally {
            hapusFolderTes($staging);
        }
    }

    /**
     * Penyalinan dropin WAJIB membersihkan cache discovery yang lahir dari boot-nya sendiri.
     *
     * Langkah itu mem-boot artisan staging untuk menanyai `artisan list`, dan boot menulis
     * `bootstrap/cache/packages.php` + `services.php` — SESUDAH `pangkasSisaBuild()` lewat.
     * Yang lolos adalah hasil discovery mesin perakit, yang bisa basi diam-diam terhadap
     * paket yang benar-benar ada di artefak. Regresi ini nyata: ia terbit di artefak sungguhan
     * dan ditangkap `.deploy/periksa-artefak.sh`, bukan oleh pembacaan kode.
     */
    public function test_penyalinan_dropin_membersihkan_cache_bootstrap(): void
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

    /**
     * mtime WAJIB bertahan melintasi penyalinan pohon.
     *
     * `copy()` menstempel waktu sekarang, dan cargo memutuskan apa yang perlu dikompilasi
     * ulang dari mtime. Tanpa ini tiap staging tampak seluruhnya baru, jadi cache `target/`
     * sebesar apa pun tak pernah menghemat satu detik pun — kegagalan yang tak bergejala
     * selain "rakitan selalu lama".
     */
    public function test_mtime_bertahan_saat_pohon_disalin(): void
    {
        $staging = sys_get_temp_dir().'/dlabsos-mtime-uji-'.getmypid();
        @mkdir($staging, 0755, true);

        try {
            (new CoreBundle($staging, fn () => null))->salinPohon();

            $sumber = base_path('artisan');
            $salinan = $staging.'/artisan';

            $this->assertFileExists($salinan);
            $this->assertSame(
                filemtime($sumber),
                filemtime($salinan),
                'mtime tak ikut tersalin — cache kompilasi cargo tak akan pernah kena.'
            );
        } finally {
            hapusFolderTes($staging);
        }
    }

    /**
     * Kunci cache kompilasi berubah begitu sasarannya berubah. Isi `target/` untuk triple
     * Rust yang berbeda tak boleh dipakai ulang, dan yang menjaganya harus nama foldernya —
     * bukan kepercayaan bahwa cargo akan menyadarinya sendiri.
     */
    public function test_kunci_cache_daemon_beda_per_sasaran_dan_rustc(): void
    {
        $linux = new CoreBundle('/tmp/x', fn () => null, BuildTarget::dari('linux-amd64'));
        $windows = new CoreBundle('/tmp/x', fn () => null, BuildTarget::dari('windows-amd64'));

        $this->assertNotSame(
            $linux->kunciCacheDaemon('rustc 1.89.0'),
            $windows->kunciCacheDaemon('rustc 1.89.0'),
        );

        $this->assertNotSame(
            $linux->kunciCacheDaemon('rustc 1.89.0'),
            $linux->kunciCacheDaemon('rustc 1.90.0'),
        );

        $this->assertStringStartsWith('linux-amd64-', $linux->kunciCacheDaemon('rustc 1.89.0'));
    }

    /**
     * Jalankan `salinDropinRepo()` dengan daftar perintah staging yang dipalsukan.
     *
     * Artisan staging dipalsukan oleh skrip PHP, bukan skrip shell: `CrossOsConventionTest`
     * menjaga inti tetap jalan di Windows, dan `sh` tak ada di sana.
     *
     * @param  list<string>  $perintah  yang akan dilaporkan `artisan list --raw` staging
     */
    private function denganDropinDisalin(array $perintah, callable $periksa, ?BuildTarget $sasaran = null, ?callable $siapkan = null): void
    {
        if (PHP_BINARY === '' || ! is_executable(PHP_BINARY)) {
            $this->markTestSkipped('Tak ada penafsir PHP yang bisa dipanggil sebagai subproses.');
        }

        $staging = sys_get_temp_dir().'/dlabsos-dropin-layak-'.getmypid();
        @mkdir($staging, 0755, true);

        $stub = $staging.'/artisan-palsu.php';
        file_put_contents($stub, '<?php echo '.var_export(implode("\n", $perintah)."\n", true).';');

        if ($siapkan) {
            $siapkan($staging);
        }

        try {
            (new CoreBundle($staging, fn () => null, $sasaran))->salinDropinRepo([PHP_BINARY, $stub]);

            $periksa($staging.'/storage/daemons/drunner/units.d');
        } finally {
            hapusFolderTes($staging);
        }
    }
}
