// stores/index.js — orchestrator: rakit semua store jadi satu `hub`, urus boot berurutan,
// wiring event daemon, dan teardown. Store saling rujuk lewat `hub` (late-bound), tanpa import silang.

import { createIdentityStore } from './identity.svelte.js';
import { createPresenceStore } from './presence.svelte.js';
import { createContactsStore } from './contacts.svelte.js';
import { createGroupsStore } from './groups.svelte.js';
import { createConversationsStore } from './conversations.svelte.js';
import { createViewStore } from './view.svelte.js';
import { createChatFacade } from './facade.js';
import { createApi } from '../lib/packageApi.js';

export function createStores({ svc, focus, ctx, dialogs }) {
    const toast = (m) => ctx?.ui?.toast?.(m);
    const hub = {};

    hub.identity = createIdentityStore({ svc, toast });
    hub.presence = createPresenceStore({ svc, toast, hub });
    hub.contacts = createContactsStore({ svc, toast, hub });
    hub.groups = createGroupsStore({ svc, toast, hub, api: createApi(ctx?.apiBase ?? '/api/plugins/dchat') });
    hub.conversations = createConversationsStore({ svc, focus, toast, hub });
    hub.chat = createChatFacade(hub); // facade domain tipis utk komponen (nol logika)
    hub.view = createViewStore({ hub, svc, ctx, focus, ...dialogs });

    let eventsTeardown = null;

    // Boot berurutan: identity dulu (myId dibutuhkan store lain) → presence (subscribe koneksi
    // sebelum contacts.ensureKnownPinned menyentuhnya) → contacts/grup → mesin percakapan
    // (join + catch-up + surface offline). Tiap langkah dibungkus try/catch supaya handshake
    // identity yang gagal tidak menggantung boot: store tetap terisi kosong dan langkah lain tetap dicoba.
    // Share windows only need identity and the direct-conversation list; joins and storage writes stay the main window's.
    async function bootLight(isAlive = () => true) {
        try { await hub.identity.boot(); } catch (_) {}
        if (!isAlive()) return;
        try { await hub.contacts.bootReadOnly(); } catch (_) {}
    }

    // `isAlive` stops the sequence once the window is gone, so no subscription or background join outlives destroy().
    async function boot(isAlive = () => true) {
        try { await hub.identity.boot(); } catch (_) { /* daemon belum terjangkau — lanjut kosong */ }
        if (!isAlive()) return;
        try { hub.presence.boot(); } catch (_) {}
        try { await hub.contacts.boot(); } catch (_) {}
        if (!isAlive()) return;
        try { hub.groups.boot(); } catch (_) {}
        try { hub.conversations.boot(); } catch (_) {}
    }

    // Wiring event daemon → mesin percakapan. Chat = perubahan doc CRDT (msg:/react:/receipt:)
    // dirutekan by prefix key. onMailboxMsg = fold kurir keandalan 1:1 ke doc. Return teardown
    // (juga disimpan supaya destroy() bisa melepasnya walau dipanggil sendiri).
    function wireEvents() {
        const c = hub.conversations;
        const unsubs = [
            svc.onChange(c.onChange),
            svc.onMailboxMsg(),
            svc.on('delivered', c.onMailboxDelivered),
            svc.on('presence', c.onPresence),
            svc.on('file', c.onFile),
            svc.on('file-progress', c.onFileProgress),
            svc.on('resync', c.onResync),
            svc.on('contacts', () => { hub.contacts.refreshContacts(); }),
        ];
        eventsTeardown = () => { unsubs.forEach((u) => u && u()); eventsTeardown = null; };
        return eventsTeardown;
    }

    function destroy() {
        if (eventsTeardown) eventsTeardown(); // lepas langganan event walau destroy dipanggil sendiri
        hub.identity.stop();
        hub.presence.stop();
        hub.conversations.stop();
        hub.groups.stop();
        hub.view.destroy();
    }

    return { hub, boot, bootLight, wireEvents, destroy };
}
