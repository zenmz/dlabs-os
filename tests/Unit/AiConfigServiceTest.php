<?php

namespace Tests\Unit;

use App\Models\Setting;
use App\Services\AiConfigService;
use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\TestCase;

/**
 * Penemuan binary `claude` — bagian yang paling gampang patah waktu core dipakai lintas OS.
 * Windows memasang CLI sebagai claude.exe/claude.cmd dan tidak punya permission bit POSIX,
 * jadi pencarian nama telanjang + is_executable() di sana selalu nihil.
 */
class AiConfigServiceTest extends TestCase
{
    use RefreshDatabase;

    public function test_folder_yang_disisir_ikut_ekstensi_windows(): void
    {
        $paths = app(AiConfigService::class)->providerStatus()['claude']['searched_paths'];

        if (PHP_OS_FAMILY === 'Windows') {
            $this->assertContains(
                rtrim((string) (getenv('USERPROFILE') ?: getenv('HOME')), '/\\').'/.local/bin/claude.exe',
                $paths,
                'installer resmi Claude Code di Windows menaruh claude.exe di ~/.local/bin'
            );
        } else {
            $this->assertContains('/usr/local/bin/claude', $paths);
        }
    }

    public function test_binary_path_manual_dipakai_apa_adanya(): void
    {
        $file = tempnam(sys_get_temp_dir(), 'claude');
        $this->assertNotFalse($file);

        Setting::updateOrCreate(['key' => 'ai'], ['value' => [
            'providers' => ['claude' => ['binary_path' => $file]],
        ]]);

        // Di POSIX file temp belum punya bit executable — override baru sah setelah di-chmod.
        if (PHP_OS_FAMILY !== 'Windows') {
            chmod($file, 0o755);
        }

        $this->assertSame($file, app(AiConfigService::class)->binaryPath('claude'));

        @unlink($file);
    }
}
