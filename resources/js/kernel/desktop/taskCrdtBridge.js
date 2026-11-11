import { p2p } from '../p2p/client.js';

let activeTopic = 'tasks:shared';
let docHandle = null;
let unsubscribe = null;
let localNodeId = null;
let isInitialized = false;

export const taskCrdtBridge = {
    get topic() {
        return activeTopic;
    },

    get isReady() {
        return isInitialized && docHandle !== null;
    },

    async init(topic = 'tasks:shared', onRemoteChange = null, onRemoteDelete = null) {
        if (isInitialized && activeTopic === topic) {
            return;
        }

        this.disconnect();
        activeTopic = topic;

        try {
            const ident = await p2p.identity();
            localNodeId = ident?.endpoint_id || 'local-node';
        } catch {
            localNodeId = 'local-node';
        }

        docHandle = p2p.doc(activeTopic);

        try {
            await docHandle.join();
        } catch {
            // p2pd mungkin sedang offline/tidak siap, degrade graceful
        }

        unsubscribe = docHandle.subscribe((change) => {
            if (!change || !change.key || !change.key.startsWith('task:')) {
                return;
            }

            const uuid = change.key.slice(5);

            if (change.value === null) {
                if (typeof onRemoteDelete === 'function') {
                    onRemoteDelete(uuid);
                }
                return;
            }

            try {
                const data = typeof change.value === 'string'
                    ? JSON.parse(change.value)
                    : change.value;

                // Anti-echo: abaikan perubahan yang dipancarkan oleh node ini sendiri
                if (data.updated_by && data.updated_by === localNodeId) {
                    return;
                }

                if (typeof onRemoteChange === 'function') {
                    onRemoteChange(data);
                }
            } catch {
                // Abaikan parsing error payload asing
            }
        });

        isInitialized = true;
    },

    async broadcastTask(task) {
        if (!docHandle) return;

        const uuid = task.uuid || String(task.id);
        const payload = {
            uuid,
            title: task.title,
            description: task.description || null,
            status: task.status || 'todo',
            priority: task.priority || 'medium',
            due_date: task.due_date || null,
            tags: task.tags || [],
            metadata: task.metadata || null,
            updated_by: localNodeId,
            updated_at: new Date().toISOString(),
        };

        try {
            await docHandle.put(`task:${uuid}`, JSON.stringify(payload));
        } catch {
            // Non-fatal jika daemon p2pd offline
        }
    },

    async broadcastDelete(uuid) {
        if (!docHandle || !uuid) return;

        try {
            await docHandle.del(`task:${uuid}`);
        } catch {
            // Non-fatal
        }
    },

    disconnect() {
        if (typeof unsubscribe === 'function') {
            unsubscribe();
            unsubscribe = null;
        }
        docHandle = null;
        isInitialized = false;
    },
};
