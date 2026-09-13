<?php

namespace App\Console\Commands;

use Illuminate\Console\Command;

/**
 * Isi `.env` instalasi baru tanpa satu pun pertanyaan.
 *
 * Ditulis di PHP, bukan di installer shell, karena installer ada DUA (`install.sh` dan
 * `install.ps1`) dan aturan "kunci mana yang wajib terisi" tak boleh hidup di dua tempat
 * yang bisa menyimpang. Keduanya memanggil perintah ini.
 *
 * IDEMPOTEN, dan itu batas yang ditegakkan: nilai yang SUDAH terisi tak pernah ditimpa.
 * Menjalankan ulang installer di instalasi yang hidup tak boleh menerbitkan APP_KEY atau
 * kredensial Reverb baru — yang pertama membuat tiap envelope KeyVault tak bisa dibuka
 * lagi, yang kedua memutus tiap tab yang sedang tersambung.
 */
class EnvInitCommand extends Command
{
    protected $signature = 'env:init
        {--port=5758 : Port HTTP yang dipakai instalasi ini, untuk menurunkan APP_URL}
        {--path= : Lokasi .env (bawaan: base_path/.env)}
        {--dry-run : Laporkan apa yang akan diisi, jangan tulis}';

    protected $description = 'Isi kunci .env yang wajib ada di instalasi baru (idempoten, tak pernah menimpa)';

    public function handle(): int
    {
        $path = $this->option('path') ?: base_path('.env');
        $contoh = base_path('.env.example');

        if (! is_file($path)) {
            if (! is_file($contoh)) {
                $this->error('.env dan .env.example dua-duanya tak ada — tak ada yang bisa dijadikan dasar.');

                return self::FAILURE;
            }

            if (! $this->option('dry-run')) {
                copy($contoh, $path);
            }
            $this->line('  .env dibuat dari .env.example');
        }

        // Saat dry-run, .env yang baru "dibuat" tadi memang belum ada di disk — yang dibaca
        // contohnya, supaya laporannya tetap mencerminkan hasil sungguhan.
        $isi = (string) file_get_contents(is_file($path) ? $path : $contoh);
        $port = (int) $this->option('port');

        // APP_KEY sengaja TIDAK di sini: `key:generate` sudah memilikinya, dan dua jalur
        // yang sama-sama bisa menerbitkan kunci aplikasi adalah dua jalur yang bisa
        // menerbitkannya dua kali.
        $nilai = [
            'APP_URL' => "http://127.0.0.1:{$port}",
            'REVERB_APP_ID' => (string) random_int(1_000_000, 9_999_999),
            'REVERB_APP_KEY' => bin2hex(random_bytes(10)),
            'REVERB_APP_SECRET' => bin2hex(random_bytes(10)),
            'AICHAT_MCP_TOKEN' => bin2hex(random_bytes(16)),
        ];

        $diisi = [];

        $bawaan = is_file($contoh) ? (string) file_get_contents($contoh) : '';

        foreach ($nilai as $kunci => $baru) {
            if (self::dikonfigurasi($isi, $bawaan, $kunci)) {
                continue;
            }

            $isi = self::setel($isi, $kunci, $baru);
            $diisi[] = $kunci;
        }

        if ($diisi === []) {
            $this->info('Semua kunci wajib sudah terisi — tak ada yang diubah.');

            return self::SUCCESS;
        }

        // Nilai rahasia TIDAK dicetak. Installer berjalan di terminal yang log-nya sering
        // ditempel ke mana-mana saat meminta bantuan.
        $this->line('  diisi: '.implode(', ', $diisi));

        if ($this->option('dry-run')) {
            $this->info('(dry-run — .env tak disentuh)');

            return self::SUCCESS;
        }

        file_put_contents($path, $isi);

        return self::SUCCESS;
    }

    /**
     * Sebuah kunci dianggap SUDAH dikonfigurasi kalau nilainya tak kosong DAN berbeda dari
     * nilai yang sama di `.env.example`.
     *
     * Syarat kedua yang membuat aturan ini benar: `APP_URL=http://localhost` di contoh itu
     * placeholder, bukan pilihan siapa pun. Menghitungnya sebagai "sudah terisi" membuat
     * instalasi di port non-bawaan menyimpan APP_URL yang menunjuk ke tempat yang salah,
     * dan tak ada yang akan menyadarinya sampai ada tautan absolut yang dibangkitkan.
     */
    private static function dikonfigurasi(string $isi, string $bawaan, string $kunci): bool
    {
        $sekarang = self::baca($isi, $kunci);

        if ($sekarang === '') {
            return false;
        }

        return $sekarang !== self::baca($bawaan, $kunci);
    }

    private static function baca(string $isi, string $kunci): string
    {
        if (! preg_match('/^'.preg_quote($kunci, '/').'=(.*)$/m', $isi, $m)) {
            return '';
        }

        return trim($m[1], " \t\"'");
    }

    private static function setel(string $isi, string $kunci, string $nilai): string
    {
        $baris = $kunci.'='.$nilai;
        $pola = '/^'.preg_quote($kunci, '/').'=.*$/m';

        if (preg_match($pola, $isi)) {
            return (string) preg_replace($pola, $baris, $isi, 1);
        }

        return rtrim($isi, "\n")."\n".$baris."\n";
    }
}
