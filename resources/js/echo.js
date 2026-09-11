import Echo from 'laravel-echo';

import Pusher from 'pusher-js';
window.Pusher = Pusher;

const reverbKey = import.meta.env.VITE_REVERB_APP_KEY;

// Broadcasting bersifat OPSIONAL. Kalau key Reverb tak dikonfigurasi (instalasi
// dengan BROADCAST_CONNECTION=log, atau build tanpa VITE_REVERB_* seperti harness
// Docker), JANGAN instantiate Echo — Pusher melempar "You must pass your app key"
// dan itu meruntuhkan SELURUH boot desktop jadi layar kosong. Konsumen sudah
// menjaga `window.Echo` boleh undefined (lihat kernel/desktop/windowStore.js:237).
if (reverbKey) {
    window.Echo = new Echo({
        broadcaster: 'reverb',
        key: reverbKey,
        wsHost: import.meta.env.VITE_REVERB_HOST,
        wsPort: import.meta.env.VITE_REVERB_PORT ?? 80,
        wssPort: import.meta.env.VITE_REVERB_PORT ?? 443,
        forceTLS: (import.meta.env.VITE_REVERB_SCHEME ?? 'https') === 'https',
        enabledTransports: ['ws', 'wss'],
    });
}
