<?php

namespace Tests\Feature\Console;

use App\Support\DaemonManager;
use Tests\TestCase;

/** Manifest tokens are read by PHP and Go; a token known to one side only passes through unexpanded. */
class DaemonTokenParityTest extends TestCase
{
    public function test_php_and_go_token_sets_match(): void
    {
        $go = base_path('daemons/drunner/unit/token.go');
        $this->assertFileExists($go);

        preg_match('/func Token\([^)]*\)[^{]*\{(.*?)\n\}/s', (string) file_get_contents($go), $m);
        $this->assertNotEmpty($m[1] ?? '', 'func Token() block not readable; if its shape changes, update this guard.');

        preg_match_all('/"(\{[A-Z_]+\})"/', $m[1], $cocok);
        $tokenGo = array_unique($cocok[1]);
        sort($tokenGo);

        // {PORT}/{SOCKET} are not compared: both derive from the daemon block, so PHP adds them only when config is given.
        $tokenPhp = array_keys(app(DaemonManager::class)->tokens('p2p', null));
        sort($tokenPhp);

        $this->assertSame(
            $tokenGo,
            $tokenPhp,
            "Himpunan token PHP dan Go berbeda. Token yang cuma dikenal satu sisi dibiarkan utuh oleh sisi lain, dan berangkat apa adanya ke argv.\nGo : ".implode(' ', $tokenGo)."\nPHP: ".implode(' ', $tokenPhp)
        );
    }

    // Cross-compile exists only on the PHP side, but native values must agree or `ready` points at a file never built.
    public function test_native_exe_value_agrees(): void
    {
        $token = app(DaemonManager::class)->tokens('p2p', null);

        $this->assertSame(PHP_OS_FAMILY === 'Windows' ? '.exe' : '', $token['{EXE}']);
        $this->assertSame('target/release', $token['{CARGO_OUT}'], 'Native target must use target/release, same as drunnerd.');
    }

    public function test_relative_build_tokens_match_in_php_and_go(): void
    {
        preg_match('/func BuildToken\([^)]*\)[^{]*\{(.*?)\n\}/s', (string) file_get_contents(base_path('daemons/drunner/unit/token.go')), $m);
        $this->assertNotEmpty($m[1] ?? '', 'func BuildToken() block not readable; if its shape changes, update this guard.');
        preg_match_all('/"(\{[A-Z_]+\})"/', $m[1], $go);

        $manajer = app(DaemonManager::class);
        $php = array_keys(array_diff_assoc($manajer->buildTokens('p2p'), $manajer->tokens('p2p')));

        $this->assertEqualsCanonicalizing($go[1], $php);
    }
}
