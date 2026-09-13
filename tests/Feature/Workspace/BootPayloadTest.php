<?php

namespace Tests\Feature\Workspace;

use Illuminate\Foundation\Testing\RefreshDatabase;
use Tests\TestCase;

/**
 * Payload `window.__DLABS_BOOT__` — satu-satunya konfigurasi yang diterima browser
 * sebelum ia fetch apa pun.
 */
class BootPayloadTest extends TestCase
{
    use RefreshDatabase;

    /**
     * Konfigurasi Reverb dikirim saat RUNTIME, bukan dipanggang ke bundle.
     *
     * Instalasi hasil `core:bundle` memakai aset yang dibangun di mesin perakit, sementara
     * kredensial Reverb-nya digenerate di mesin pemakai saat pasang. Nilai yang dipanggang
     * tak akan pernah cocok dengan yang dipakai server.
     */
    public function test_payload_membawa_konfigurasi_reverb(): void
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

    /**
     * Secret Reverb tak pernah menyeberang ke browser — hanya app key, yang memang publik.
     */
    public function test_secret_reverb_tak_pernah_dikirim_ke_browser(): void
    {
        config([
            'broadcasting.connections.reverb.key' => 'kunci-uji',
            'broadcasting.connections.reverb.secret' => 'RAHASIA-JANGAN-BOCOR',
        ]);

        $respons = $this->get('/');

        $respons->assertDontSee('RAHASIA-JANGAN-BOCOR');
        $this->assertArrayNotHasKey('secret', $respons->viewData('boot')['reverb']);
    }

    /**
     * Tanpa kunci, payload-nya `null` — dan itu kontrak, bukan kebetulan: `echo.js` memakai
     * ketiadaannya untuk TIDAK menginstansiasi Echo sama sekali. Pusher melempar "You must
     * pass your app key" kalau tetap diinstansiasi, dan itu meruntuhkan seluruh boot desktop
     * jadi layar kosong.
     */
    public function test_tanpa_kunci_payload_reverb_null(): void
    {
        config(['broadcasting.connections.reverb.key' => '']);

        $this->assertNull($this->get('/')->viewData('boot')['reverb']);
    }
}
