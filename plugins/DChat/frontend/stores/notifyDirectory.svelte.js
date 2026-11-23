// Shares names, mutes and the open conversation with the kernel notifier, which runs even when this window is closed.
import { writeNotifyDirectory } from '@dlabsos/kernel/lib/chatNotify.js';
import { releaseViewingConversation, reportViewingConversation } from '@dlabsos/kernel/desktop/p2pNotify.js';

export function startNotifyDirectory(hub, windowId) {
    const stopEffects = $effect.root(() => {
        $effect(() => {
            const self = hub.identity.myId;
            if (!self) return;
            const list = hub.conversations.convList;
            const names = {};
            for (const c of hub.contacts.contacts) if (c.endpoint_id && c.name) names[c.endpoint_id] = c.name;
            const conversations = {};
            for (const c of list) conversations[c.topic] = { title: c.title, group: c.kind === 'group' };
            writeNotifyDirectory(localStorage, {
                self,
                muted: list.filter((c) => c.muted).map((c) => c.topic),
                conversations,
                names,
            });
        });
        $effect(() => {
            reportViewingConversation(windowId, hub.conversations.currentTopic);
        });
    });
    return () => {
        stopEffects();
        releaseViewingConversation(windowId);
    };
}
