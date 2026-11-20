<?php

namespace App\Console\Commands;

use Illuminate\Console\Command;

/** Idempotent: already-filled values are never overwritten, so re-running an installer keeps credentials stable. */
class EnvInitCommand extends Command
{
    protected $signature = 'env:init
        {--port=5758 : HTTP port used by this installation, to derive APP_URL}
        {--path= : Location of .env (default: base_path/.env)}
        {--dry-run : Report what would be filled, do not write}';

    protected $description = 'Fill the required .env keys on a fresh install (idempotent, never overwrites)';

    public function handle(): int
    {
        $path = $this->option('path') ?: base_path('.env');
        $contoh = base_path('.env.example');

        if (! is_file($path)) {
            if (! is_file($contoh)) {
                $this->error('Neither .env nor .env.example exists — nothing to base on.');

                return self::FAILURE;
            }

            if (! $this->option('dry-run')) {
                copy($contoh, $path);
            }
            $this->line('  .env created from .env.example');
        }

        // In dry-run the "created" .env is not on disk, so the example is read instead.
        $isi = (string) file_get_contents(is_file($path) ? $path : $contoh);
        $port = (int) $this->option('port');

        // APP_KEY is deliberately absent: `key:generate` owns it.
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
            if (self::isConfigured($isi, $bawaan, $kunci)) {
                continue;
            }

            $isi = self::setKey($isi, $kunci, $baru);
            $diisi[] = $kunci;
        }

        if ($diisi === []) {
            $this->info('All required keys are already set — nothing changed.');

            return self::SUCCESS;
        }

        // Secret values are never printed: installer logs get pasted around.
        $this->line('  filled: '.implode(', ', $diisi));

        if ($this->option('dry-run')) {
            $this->info('(dry-run — .env untouched)');

            return self::SUCCESS;
        }

        file_put_contents($path, $isi);

        return self::SUCCESS;
    }

    /** Configured = non-empty AND different from `.env.example` (whose values are placeholders). */
    private static function isConfigured(string $isi, string $bawaan, string $kunci): bool
    {
        $sekarang = self::readKey($isi, $kunci);

        if ($sekarang === '') {
            return false;
        }

        return $sekarang !== self::readKey($bawaan, $kunci);
    }

    private static function readKey(string $isi, string $kunci): string
    {
        if (! preg_match('/^'.preg_quote($kunci, '/').'=(.*)$/m', $isi, $m)) {
            return '';
        }

        return trim($m[1], " \t\"'");
    }

    private static function setKey(string $isi, string $kunci, string $nilai): string
    {
        $baris = $kunci.'='.$nilai;
        $pola = '/^'.preg_quote($kunci, '/').'=.*$/m';

        if (preg_match($pola, $isi)) {
            return (string) preg_replace($pola, $baris, $isi, 1);
        }

        return rtrim($isi, "\n")."\n".$baris."\n";
    }
}
