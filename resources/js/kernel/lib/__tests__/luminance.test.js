// node --test: wallpaper brightness -> text tone.
import { test } from 'node:test';
import assert from 'node:assert/strict';

import { analysisUrl, luminanceOf, toneFor, LIGHT_WALLPAPER_MIN } from '../luminance.js';

const px = (...rgba) => new Uint8ClampedArray(rgba);
const near = (a, b) => assert.ok(Math.abs(a - b) < 1e-9, `${a} != ${b}`);

test('luminanceOf: white is 1, black is 0, transparent pixels are skipped', () => {
    near(luminanceOf(px(255, 255, 255, 255)), 1);
    near(luminanceOf(px(0, 0, 0, 255)), 0);
    near(luminanceOf(px(255, 255, 255, 255, 0, 0, 0, 0)), 1);
    assert.equal(luminanceOf(px(0, 0, 0, 0)), null);
});

test('luminanceOf: green weighs more than blue', () => {
    assert.ok(luminanceOf(px(0, 255, 0, 255)) > luminanceOf(px(0, 0, 255, 255)));
});

test('toneFor: threshold and unknown', () => {
    assert.equal(toneFor(LIGHT_WALLPAPER_MIN), 'light');
    assert.equal(toneFor(LIGHT_WALLPAPER_MIN - 0.01), 'dark');
    assert.equal(toneFor(null), null);
});

test('analysisUrl: shrinks Unsplash photos, leaves other URLs alone', () => {
    const u = new URL(analysisUrl('https://images.unsplash.com/photo-1?auto=format&w=2400&q=70'));
    assert.equal(u.searchParams.get('w'), '64');
    assert.equal(analysisUrl('/storage/bg.jpg'), '/storage/bg.jpg');
});
