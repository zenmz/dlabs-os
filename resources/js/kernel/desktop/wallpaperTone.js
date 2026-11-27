import { background, DEFAULT_PHOTO_URL } from './backgroundStore.js';
import { analysisUrl, luminanceOf, toneFor } from '../lib/luminance.js';
import { warn } from '../lib/log.js';

// Sets body[data-wallpaper="light|dark"] from the photo's brightness so text drawn straight on the wallpaper (Greeting) can pick a readable ink; absent = unknown, follow the theme.
const SIZE = 32;
let requestId = 0;

function setTone(tone) {
    if (tone) document.body.dataset.wallpaper = tone;
    else delete document.body.dataset.wallpaper;
}

function analyse(url) {
    const id = ++requestId;
    const img = new Image();
    img.crossOrigin = 'anonymous';
    img.decoding = 'async';
    img.onload = () => {
        if (id !== requestId) return;
        try {
            const canvas = document.createElement('canvas');
            canvas.width = SIZE;
            canvas.height = SIZE;
            const g = canvas.getContext('2d', { willReadFrequently: true });
            g.drawImage(img, 0, 0, SIZE, SIZE);
            // upper-centre band: where the clock and greeting sit under the default layout
            const band = g.getImageData(SIZE * 0.2, 0, SIZE * 0.6, SIZE * 0.6).data;
            setTone(toneFor(luminanceOf(band)));
        } catch (e) {
            warn('wallpaperTone', 'could not read wallpaper pixels; text follows the theme', e);
            setTone(null);
        }
    };
    img.onerror = () => {
        if (id === requestId) setTone(null);
    };
    img.src = analysisUrl(url);
}

background.subscribe((photo) => analyse(photo?.full ?? DEFAULT_PHOTO_URL));
