// stores/index.js — orchestrator: assembles all stores into one `hub`, runs the ordered boot, wires daemon
// events, and tears down. Stores reference each other through `hub` (late-bound), without cross imports.

import { createIdentityStore } from './identity.svelte.js';
import { createPresenceStore } from './presence.svelte.js';
import { createContactsStore } from './contacts.svelte.js';
import { createGroupsStore } from './groups.svelte.js';
import { createConversationsStore } from './conversations.svelte.js';
import { createViewStore } from './view.svelte.js';
import { createChatFacade } from './facade.js';
import { createApi } from '../lib/packageApi.js';
import { tSync } from '@dlabsos/i18n';

export function createStores({ svc, focus, ctx, dialogs }) {
    const toast = (m) => ctx?.ui?.toast?.(m);
    const hub = {};

    hub.identity = createIdentityStore({ svc, toast });
    hub.presence = createPresenceStore({ svc, toast, hub });
    hub.contacts = createContactsStore({ svc, toast, hub, t: (key, params) => tSync(key, params, 'dchat') });
    hub.groups = createGroupsStore({ svc, toast, hub, api: createApi(ctx?.apiBase ?? '/api/plugins/dchat') });
    hub.conversations = createConversationsStore({ svc, focus, toast, hub });
    hub.chat = createChatFacade(hub); // thin domain facade for components (no logic)
    hub.view = createViewStore({ hub, svc, ctx, focus, ...dialogs });

    let eventsTeardown = null;

    // Ordered boot: identity first (other stores need myId) → presence (subscribe to connections before
    // contacts.ensureKnownPinned touches them) → contacts/groups → conversation engine (join + catch-up + surface
    // offline). Each step is wrapped in try/catch so a failed identity handshake does not hang boot: stores stay
    // empty and the other steps are still tried.
    // Share windows only need identity and the direct-conversation list; joins and storage writes stay the main window's.
    async function bootLight(isAlive = () => true) {
        try { await hub.identity.boot(); } catch (_) {}
        if (!isAlive()) return;
        try { await hub.contacts.bootReadOnly(); } catch (_) {}
    }

    // `isAlive` stops the sequence once the window is gone, so no subscription or background join outlives destroy().
    async function boot(isAlive = () => true) {
        try { await hub.identity.boot(); } catch (_) { /* daemon unreachable — continue empty */ }
        if (!isAlive()) return;
        try { hub.presence.boot(); } catch (_) {}
        try { await hub.contacts.boot(); } catch (_) {}
        if (!isAlive()) return;
        try { hub.groups.boot(); } catch (_) {}
        try { hub.conversations.boot(); } catch (_) {}
    }

    // Wire daemon events → conversation engine. Chat = CRDT doc changes (msg:/react:/receipt:) routed by key prefix; onMailboxMsg folds the 1:1 reliability courier into the doc. Returns a teardown (also stored so destroy() can release it when called directly).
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
        if (eventsTeardown) eventsTeardown(); // release event subscriptions even if destroy is called directly
        hub.identity.stop();
        hub.presence.stop();
        hub.conversations.stop();
        hub.groups.stop();
        hub.view.destroy();
    }

    return { hub, boot, bootLight, wireEvents, destroy };
}
