<?php

namespace App\Console\Commands;

use App\Support\Daemon\RunnerService;
use Illuminate\Console\Command;
use RuntimeException;

/**
 * Daftarkan `drunnerd` ke service-manager OS, dengan path diturunkan dari base_path().
 *
 * Menggantikan penyalinan tangan deploy/launchd/com.dlabs.server-test.runner.plist,
 * yang menghardcode satu path absolut dan karena itu hanya benar di satu mesin —
 * instalasi hasil bundle mendarat di folder lain dan akan menjalankan drunnerd milik
 * instalasi yang salah, atau tak menjalankan apa pun.
 */
class RunnerInstallCommand extends Command
{
    protected $signature = 'runner:install
        {--addr= : Alamat HTTP runner (bawaan 127.0.0.1:3034)}
        {--label= : Nama descriptor service. Bawaannya satu untuk seluruh mesin — override HANYA untuk instalasi kedua yang sengaja dijalankan berdampingan (mis. uji bundle), supaya ia tak mencabut runner yang sedang memegang produksi}
        {--uninstall : Lepas runner dari service-manager + hapus descriptor-nya}
        {--dry-run : Cetak descriptor yang akan ditulis, jangan sentuh service-manager}';

    protected $description = 'Pasang drunnerd ke launchd/systemd/Task Scheduler untuk instalasi ini';

    public function handle(): int
    {
        $runner = new RunnerService(
            $this->option('label') ?: RunnerService::DEFAULT_LABEL,
            $this->option('addr') ?: RunnerService::DEFAULT_ADDR,
        );

        try {
            return $this->option('uninstall')
                ? $this->lepas($runner)
                : $this->pasang($runner);
        } catch (RuntimeException $e) {
            $this->error($e->getMessage());

            return self::FAILURE;
        }
    }

    private function pasang(RunnerService $runner): int
    {
        if (! is_file($runner->binaryPath())) {
            $this->error('Binary runner tak ada: '.$runner->binaryPath());
            $this->line('  Bangun dulu: cd daemons/drunner && go build -o ../../storage/daemons/drunner/drunnerd .');

            return self::FAILURE;
        }

        if ($this->option('dry-run')) {
            $hasil = $runner->install(tulis: false);
            $this->line($runner->render());
            $this->info(($hasil['changed'] ? 'AKAN berubah' : 'sudah sama').': '.$hasil['path'].' (dry-run)');

            return self::SUCCESS;
        }

        $hasil = $runner->install();

        // Mesin tanpa service-manager (container Linux tak punya systemd) BUKAN kegagalan
        // pemasangan: seluruh langkah lain sudah selesai, dan yang tersisa cuma "siapa yang
        // menyalakan runner saat boot". Yang tak boleh terjadi adalah diam — perintah
        // manualnya dicetak utuh, supaya orang tak perlu menebak argv-nya.
        if (! $runner->serviceManagerTersedia()) {
            $this->warn('Tak ada service-manager di mesin ini — descriptor ditulis, tapi runner TIDAK didaftarkan.');
            $this->line('  Descriptor: '.$hasil['path']);
            $this->line('  Jalankan runner sendiri:');
            $this->line('    '.$runner->perintahManual());

            return self::SUCCESS;
        }

        $runner->bootstrap($hasil['changed']);

        $this->info('Runner terpasang: '.$hasil['path'].($hasil['changed'] ? ' (ditulis ulang + restart)' : ' (tak berubah)'));

        return self::SUCCESS;
    }

    private function lepas(RunnerService $runner): int
    {
        if ($this->option('dry-run')) {
            $this->info('Akan dilepas: '.$runner->unitPath().' (dry-run)');

            return self::SUCCESS;
        }

        $runner->remove();
        $this->info('Runner dilepas: '.$runner->unitPath());

        return self::SUCCESS;
    }
}
