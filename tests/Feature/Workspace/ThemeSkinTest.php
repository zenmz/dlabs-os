<?php

use App\Models\Setting;

it('daftar tema memuat mickey & terminal bawaan', function () {
    $res = $this->getJson('/api/themes')->assertOk();

    $slugs = collect($res->json('themes'))->pluck('slug');
    expect($slugs)->toContain('mickey')->toContain('terminal');
});

it('menyajikan CSS tema sebagai text/css', function () {
    $this->get('/api/themes/mickey/css')
        ->assertOk()
        ->assertHeader('content-type', 'text/css; charset=utf-8')
        ->assertSee("data-skin='mickey'", escape: false);
});

it('404 untuk tema tak ada', function () {
    $this->get('/api/themes/tidak-ada/css')->assertNotFound();
});

it('404 untuk slug tak valid (guard regex)', function () {
    $this->get('/api/themes/Bad_Slug/css')->assertNotFound();
});

it('skin default saat belum diset', function () {
    $this->getJson('/api/desktop-preferences/skin')
        ->assertOk()
        ->assertJson(['skin' => 'default']);
});

it('menyimpan skin ke tema terpasang', function () {
    $this->putJson('/api/desktop-preferences/skin', ['skin' => 'terminal'])
        ->assertOk()
        ->assertJson(['skin' => 'terminal']);

    expect(Setting::where('key', 'desktop_skin')->value('value'))->toBe('terminal');
});

it('menolak skin tema yang tak terpasang', function () {
    $this->putJson('/api/desktop-preferences/skin', ['skin' => 'hantu'])
        ->assertStatus(422);

    expect(Setting::where('key', 'desktop_skin')->value('value'))->toBeNull();
});

it('menerima skin default untuk melepas tema', function () {
    Setting::updateOrCreate(['key' => 'desktop_skin'], ['value' => 'mickey']);

    $this->putJson('/api/desktop-preferences/skin', ['skin' => 'default'])
        ->assertOk()
        ->assertJson(['skin' => 'default']);
});
