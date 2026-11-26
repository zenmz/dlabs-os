// Shares names, mutes and the open conversation with the boot-time notifier, which runs even when this window is closed.
import { writeNotifyDirectory } from '../lib/chatNotify.js';
import { releaseViewingConversation, reportViewingConversation } from '../notify/messages.js';

export function startNotifyDirectory(hub, windowId, notify) {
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
            const topic = hub.conversations.currentTopic;
            reportViewingConversation(windowId, topic);
            // Opening a conversation reads it, so its notifications leave the unread count.
            if (topic) notify?.resolve({ group_key: topic }).catch(() => {});
        });
    });
    return () => {
        stopEffects();
        releaseViewingConversation(windowId);
    };
}
