<?php

use App\Models\Setting;
use App\Services\P2pService;
use Illuminate\Support\Facades\File;

beforeEach(function () {
    Setting::query()->delete();
});

it('menggunakan default dietnyaman.co.id:8084 pada konfigurasi p2p', function () {
    expect(P2pService::DEFAULT_PRESENCE_URL)->toBe('http://dietnyaman.co.id:8084')
        ->and(config('p2p.presence_url'))->toBe('http://dietnyaman.co.id:8084');
});

it('mengembalikan dietnyaman.co.id:8084 saat tidak ada override setting', function () {
    $service = app(P2pService::class);

    expect($service->presenceUrl())->toBe('http://dietnyaman.co.id:8084');
});

it('mengabaikan override usang presence.dlabs.id dan difallback ke dietnyaman.co.id:8084', function () {
    Setting::create([
        'key' => 'p2p_config',
        'value' => [
            'relay_url' => '',
            'presence_url' => 'https://presence.dlabs.id',
        ],
    ]);

    $service = app(P2pService::class);

    expect($service->presenceUrl())->toBe('http://dietnyaman.co.id:8084');
});

it('menuliskan dietnyaman.co.id:8084 ke berkas config daemon saat writeDaemonConfig', function () {
    $tempPath = sys_get_temp_dir().'/p2p_test_config_'.uniqid().'.json';
    config(['p2p.config_path' => $tempPath]);

    $service = app(P2pService::class);
    $service->writeDaemonConfig();

    expect(file_exists($tempPath))->toBeTrue();

    $content = json_decode((string) file_get_contents($tempPath), true);
    expect($content['presence_url'])->toBe('http://dietnyaman.co.id:8084');

    File::delete($tempPath);
});

it('endpoint /api/p2p/config menyajikan presence_url dietnyaman.co.id:8084', function () {
    $response = $this->getJson('/api/p2p/config');

    $response->assertOk()
        ->assertJsonPath('presence_url', 'http://dietnyaman.co.id:8084');
});
