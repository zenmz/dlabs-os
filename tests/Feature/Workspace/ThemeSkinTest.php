<?php

use App\Models\Setting;

it('theme list contains the bundled mickey & terminal', function () {
    $res = $this->getJson('/api/themes')->assertOk();

    $slugs = collect($res->json('themes'))->pluck('slug');
    expect($slugs)->toContain('mickey')->toContain('terminal');
});

it('serves theme CSS as text/css', function () {
    $this->get('/api/themes/mickey/css')
        ->assertOk()
        ->assertHeader('content-type', 'text/css; charset=utf-8')
        ->assertSee("data-skin='mickey'", escape: false);
});

it('404 for a missing theme', function () {
    $this->get('/api/themes/tidak-ada/css')->assertNotFound();
});

it('404 for an invalid slug (regex guard)', function () {
    $this->get('/api/themes/Bad_Slug/css')->assertNotFound();
});

it('default skin when not set', function () {
    $this->getJson('/api/desktop-preferences/skin')
        ->assertOk()
        ->assertJson(['skin' => 'default']);
});

it('stores the skin on an installed theme', function () {
    $this->putJson('/api/desktop-preferences/skin', ['skin' => 'terminal'])
        ->assertOk()
        ->assertJson(['skin' => 'terminal']);

    expect(Setting::where('key', 'desktop_skin')->value('value'))->toBe('terminal');
});

it('rejects a skin for a theme that is not installed', function () {
    $this->putJson('/api/desktop-preferences/skin', ['skin' => 'hantu'])
        ->assertStatus(422);

    expect(Setting::where('key', 'desktop_skin')->value('value'))->toBeNull();
});

it('accepts the default skin to release the theme', function () {
    Setting::updateOrCreate(['key' => 'desktop_skin'], ['value' => 'mickey']);

    $this->putJson('/api/desktop-preferences/skin', ['skin' => 'default'])
        ->assertOk()
        ->assertJson(['skin' => 'default']);
});
