// Orchestrator: assembles the focused stores into one `hub`, runs the ordered boot, wires daemon events and teardown. Stores reference each other via `hub` (late-bound), with no cross imports between store modules.

import { createIdentityStore } from './identity.svelte.js';
import { createPresenceStore } from './presence.svelte.js';
import { createContactsStore } from './contacts.svelte.js';
import { createGroupsStore } from './groups.svelte.js';
import { createConversationsStore } from './conversations.svelte.js';
import { createViewStore } from './view.svelte.js';
import { createChatFacade } from './facade.js';
import { tSync } from '@dlabsos/i18n';

const tr = (key, params) => tSync(key, params, 'dchat');

export function createStores({ svc, focus, ctx, dialogs }) {
    const toast = (m) => ctx?.ui?.toast?.(m);
    const hub = {};

    hub.identity = createIdentityStore({ svc, toast });
    hub.presence = createPresenceStore({ svc, toast, hub });
    hub.contacts = createContactsStore({ svc, toast, hub, t: tr });
    hub.groups = createGroupsStore({ svc, toast, hub });
    hub.conversations = createConversationsStore({ svc, focus, toast, hub });
    hub.chat = createChatFacade(hub); // thin domain facade for components (no logic)
    hub.view = createViewStore({ hub, svc, ctx, focus, ...dialogs });

    let eventsTeardown = null;

    // Ordered boot: identity first (other stores need myId) → presence (subscribe to connections BEFORE contacts.ensureKnownPinned touches them) → contacts/groups → conversation engine (join + catch-up + surface offline). Wrapped in try/catch: if the identity handshake fails HARD (not a null resolve) boot must not hang; stores stay initialized (empty) and remaining steps run best-effort.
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
        hub.view.destroy();
    }

    return { hub, boot, bootLight, wireEvents, destroy };
}
