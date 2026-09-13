<?php

namespace App\Widgets\AiChat\Tests\Feature;

use App\Widgets\AiChat\Services\AiChatService;
use Tests\TestCase;

/**
 * Terjemahan error aichatd sebelum sampai ke UI. Murni fungsi — tak menyentuh socket
 * daemon maupun Claude CLI, sama seperti AiChatGuardTest.
 */
class AiChatDaemonErrorTest extends TestCase
{
    public function test_error_kredensial_dijelaskan_bukan_diteruskan_mentah(): void
    {
        $pesan = AiChatService::describeDaemonError('Not logged in · Please run /login');

        $this->assertStringContainsString('claude login', $pesan);
        // Sumber kredensial beda per OS: Keychain di macOS, credential store CLI di Windows.
        $this->assertStringContainsString(
            PHP_OS_FAMILY === 'Windows' ? 'credential store' : 'Keychain',
            $pesan
        );
        $this->assertStringContainsString('Not logged in', $pesan, 'pesan asli CLI tetap dibawa');
    }

    public function test_login_expired_ikut_dijelaskan(): void
    {
        $this->assertStringContainsString(
            'claude login',
            AiChatService::describeDaemonError('Login expired · Please run /login')
        );
    }

    public function test_error_lain_diteruskan_apa_adanya(): void
    {
        $this->assertSame(
            'aichatd gagal memproses pesan: broken pipe',
            AiChatService::describeDaemonError('aichatd gagal memproses pesan: broken pipe')
        );
    }

    public function test_error_kosong_pakai_pesan_default(): void
    {
        $this->assertSame('aichatd gagal memproses pesan.', AiChatService::describeDaemonError(''));
    }
}
