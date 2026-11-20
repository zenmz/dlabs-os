<?php

namespace Tests\Feature\Workspace;

use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\TestCase;

/** The `window.__DLABS_BOOT__` payload: the only configuration the browser gets before fetching anything. */
class BootPayloadTest extends TestCase
{
    use RefreshDatabase;

    // Reverb config is sent at RUNTIME, not baked into the bundle: core:bundle assets are built elsewhere than where credentials are generated.
    public function test_payload_carries_reverb_config(): void
    {
        config([
            'broadcasting.connections.reverb.key' => 'kunci-uji',
            'broadcasting.connections.reverb.options.host' => '127.0.0.1',
            'broadcasting.connections.reverb.options.port' => 8081,
            'broadcasting.connections.reverb.options.scheme' => 'http',
        ]);

        $boot = $this->get('/')->viewData('boot');

        $this->assertSame('kunci-uji', $boot['reverb']['key']);
        $this->assertSame('127.0.0.1', $boot['reverb']['host']);
        $this->assertSame(8081, $boot['reverb']['port']);
        $this->assertSame('http', $boot['reverb']['scheme']);
    }

    /** The Reverb secret never reaches the browser, only the (public) app key. */
    public function test_reverb_secret_is_never_sent_to_browser(): void
    {
        config([
            'broadcasting.connections.reverb.key' => 'kunci-uji',
            'broadcasting.connections.reverb.secret' => 'RAHASIA-JANGAN-BOCOR',
        ]);

        $respons = $this->get('/');

        $respons->assertDontSee('RAHASIA-JANGAN-BOCOR');
        $this->assertArrayNotHasKey('secret', $respons->viewData('boot')['reverb']);
    }

    // Without a key the payload is `null` by contract: echo.js then skips instantiating Echo, which would otherwise throw and blank the desktop.
    public function test_without_key_reverb_payload_is_null(): void
    {
        config(['broadcasting.connections.reverb.key' => '']);

        $this->assertNull($this->get('/')->viewData('boot')['reverb']);
    }
}
