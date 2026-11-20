<?php

namespace Tests\Feature\Console;

use Illuminate\Contracts\Console\Kernel;
use Illuminate\Foundation\Console\KeyGenerateCommand;
use Tests\TestCase;

/** A package command registered later silently overrides a Laravel core command of the same name. */
class CommandNameCollisionTest extends TestCase
{
    public function test_key_generate_stays_laravels(): void
    {
        $this->assertInstanceOf(
            KeyGenerateCommand::class,
            $this->app->make(Kernel::class)->all()['key:generate'],
            'key:generate must stay Laravel\'s APP_KEY filler; if a package/kit takes the name, a fresh install cannot be bootstrapped.'
        );
    }

    public function test_no_laravel_core_command_is_hijacked_by_a_package(): void
    {
        // Names used by bootstrap and maintenance paths; hijacking one breaks a fresh install.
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
