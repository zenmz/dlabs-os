import Echo from 'laravel-echo';

import Pusher from 'pusher-js';
window.Pusher = Pusher;

// Config comes from the RUNTIME payload (window.__DLABS_BOOT__, see DesktopController), not import.meta.env.VITE_REVERB_* baked at `npm run build`: a `core:bundle` install generates Reverb credentials on the user's machine, so baked values would never match and cross-tab sync would silently never connect.
const reverb = window.__DLABS_BOOT__?.reverb;

// Broadcasting is OPTIONAL: when Reverb is not configured (BROADCAST_CONNECTION=log, Docker harness) do NOT instantiate Echo, since Pusher throws "You must pass your app key" and blanks the whole desktop boot.
// Consumers already tolerate `window.Echo` being undefined (see kernel/desktop/windowStore.js).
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
