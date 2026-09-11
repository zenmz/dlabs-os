<?php

namespace Tests\Feature\Console;

use Illuminate\Contracts\Console\Kernel;
use Illuminate\Foundation\Console\KeyGenerateCommand;
use Tests\TestCase;

/**
 * Command paket & kit didaftarkan ke registri yang sama dengan command Laravel,
 * dan yang terdaftar belakangan MENANG tanpa satu peringatan pun. Ongkosnya
 * cuma terasa di instalasi baru: `key:generate` sempat dipegang kit lisensi,
 * jadi `.env` tak pernah bisa diisi APP_KEY lewat perintah yang ada di seluruh
 * dokumentasi Laravel — dan galatnya ("Not enough arguments: role") tak
 * menunjuk sebabnya sama sekali.
 */
class CommandNameCollisionTest extends TestCase
{
    public function test_key_generate_tetap_milik_laravel(): void
    {
        $this->assertInstanceOf(
            KeyGenerateCommand::class,
            $this->app->make(Kernel::class)->all()['key:generate'],
            'key:generate harus tetap pengisi APP_KEY bawaan Laravel — kalau paket/kit merebut namanya, instalasi baru tak bisa di-bootstrap.'
        );
    }

    public function test_tak_ada_command_inti_laravel_yang_direbut_paket(): void
    {
        // Nama yang dipakai jalur bootstrap & perawatan. Merebut salah satunya
        // mematahkan instalasi baru, bukan fitur paketnya.
        $dilindungi = ['key:generate', 'migrate', 'config:clear', 'cache:clear', 'route:list', 'optimize'];

        $commands = $this->app->make(Kernel::class)->all();
        $direbut = [];

        foreach ($dilindungi as $nama) {
            $kelas = $commands[$nama] ?? null;

            if ($kelas !== null && ! str_starts_with($kelas::class, 'Illuminate\\')) {
                $direbut[] = $nama.' → '.$kelas::class;
            }
        }

        $this->assertSame([], $direbut, 'command inti Laravel direbut: '.implode(', ', $direbut));
    }
}
