<?php

use App\Support\ProtectedPackage;

test('preferences have working defaults without any setup', function () {
    $prefs = $this->getJson('/api/plugins/dcalendar/preferences')->assertOk()->json('preferences');

    expect($prefs['working_hours']['1'])->toBe(['start' => '09:00', 'end' => '17:00'])
        ->and($prefs['working_hours']['6'])->toBeNull()
        ->and($prefs['reminders']['timed'])->toBe([10]);
});

test('a partial update keeps the other fields', function () {
    $hours = ['0' => null, '1' => ['start' => '08:00', 'end' => '12:00'], '2' => null, '3' => null, '4' => null, '5' => null, '6' => null];
    $this->putJson('/api/plugins/dcalendar/preferences', ['working_hours' => $hours, 'timezone' => 'Asia/Jakarta'])->assertOk();

    $prefs = $this->getJson('/api/plugins/dcalendar/preferences')->json('preferences');
    expect($prefs['working_hours']['1'])->toBe(['start' => '08:00', 'end' => '12:00'])
        ->and($prefs['timezone'])->toBe('Asia/Jakarta')
        ->and($prefs['reminders']['timed'])->toBe([10]);
});

test('working hours that end before they start are rejected', function () {
    $hours = ['0' => null, '1' => ['start' => '17:00', 'end' => '09:00'], '2' => null, '3' => null, '4' => null, '5' => null, '6' => null];
    $this->putJson('/api/plugins/dcalendar/preferences', ['working_hours' => $hours])->assertUnprocessable();
    $this->putJson('/api/plugins/dcalendar/preferences', ['timezone' => 'Mars/Olympus'])->assertUnprocessable();
});

test('the DCalendar plugin and its Today widget are protected, so the release bundle ships both', function () {
    expect(ProtectedPackage::fromManifestPath(base_path('plugins/DCalendar/manifest.json')))->toBeTrue()
        ->and(ProtectedPackage::fromManifestPath(base_path('widgets/DCalendar/manifest.json')))->toBeTrue();
});

test('uninstalling either part is refused', function () {
    $this->artisan('plugin:uninstall', ['slug' => 'dcalendar', '--force' => true])->assertFailed();
    $this->artisan('widget:uninstall', ['slug' => 'dcalendar-today', '--force' => true])->assertFailed();

    expect(is_file(base_path('plugins/DCalendar/manifest.json')))->toBeTrue()
        ->and(is_file(base_path('widgets/DCalendar/manifest.json')))->toBeTrue();
});
