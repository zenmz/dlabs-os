<?php

namespace App\Widgets\AiChat\Tests\Feature;

use App\Widgets\AiChat\Services\AiChatService;
use Tests\TestCase;

/** Pure function: touches neither the daemon socket nor the Claude CLI. */
class AiChatDaemonErrorTest extends TestCase
{
    public function test_credential_error_is_explained_not_passed_through_raw(): void
    {
        $message = AiChatService::describeDaemonError('Not logged in · Please run /login');

        $this->assertStringContainsString('claude login', $message);
        // Credential source differs per OS: Keychain on macOS, the CLI credential store on Windows.
        $this->assertStringContainsString(
            PHP_OS_FAMILY === 'Windows' ? 'credential store' : 'Keychain',
            $message
        );
        $this->assertStringContainsString('Not logged in', $message, 'original CLI message is kept');
    }

    public function test_login_expired_is_explained_too(): void
    {
        $this->assertStringContainsString(
            'claude login',
            AiChatService::describeDaemonError('Login expired · Please run /login')
        );
    }

    public function test_other_errors_pass_through_unchanged(): void
    {
        $this->assertSame(
            'aichatd failed to process the message: broken pipe',
            AiChatService::describeDaemonError('aichatd failed to process the message: broken pipe')
        );
    }

    public function test_empty_error_uses_default_message(): void
    {
        $this->assertSame('aichatd failed to process the message.', AiChatService::describeDaemonError(''));
    }
}
