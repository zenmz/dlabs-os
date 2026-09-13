import Echo from 'laravel-echo';

import Pusher from 'pusher-js';
window.Pusher = Pusher;

// Konfigurasi datang dari payload RUNTIME (window.__DLABS_BOOT__, lihat DesktopController),
// bukan dari import.meta.env.VITE_REVERB_* yang dipanggang saat `npm run build`. Instalasi
// hasil `core:bundle` memakai aset yang dibangun di mesin perakit sementara kredensial
// Reverb-nya digenerate di mesin pemakai saat pasang — nilai yang dipanggang tak akan pernah
// cocok, dan gejalanya bukan galat melainkan sinkronisasi antar-tab yang tak pernah nyambung.
const reverb = window.__DLABS_BOOT__?.reverb;

// Broadcasting bersifat OPSIONAL. Kalau Reverb tak dikonfigurasi (instalasi dengan
// BROADCAST_CONNECTION=log, atau harness Docker), JANGAN instantiate Echo — Pusher melempar
// "You must pass your app key" dan itu meruntuhkan SELURUH boot desktop jadi layar kosong.
// Konsumen sudah menjaga `window.Echo` boleh undefined (lihat kernel/desktop/windowStore.js).
if (reverb?.key) {
    window.Echo = new Echo({
        broadcaster: 'reverb',
        key: reverb.key,
        wsHost: reverb.host,
        wsPort: reverb.port ?? 80,
        wssPort: reverb.port ?? 443,
        forceTLS: (reverb.scheme ?? 'https') === 'https',
        enabledTransports: ['ws', 'wss'],
    });
}
