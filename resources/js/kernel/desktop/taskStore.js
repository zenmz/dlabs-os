import { writable, derived } from 'svelte/store';
import { taskCrdtBridge } from './taskCrdtBridge.js';

const initialState = {
    tasks: [],
    summary: { total: 0, todo: 0, in_progress: 0, done: 0 },
    loading: false,
    error: '',
    filter: 'all', // 'all' | 'todo' | 'in_progress' | 'done'
    search: '',
    activeView: 'list', // 'list' | 'kanban' | 'calendar'
    p2pSyncEnabled: true,
    activeBoardTopic: 'tasks:shared',
    crdtReady: false,
};

const store = writable(initialState);

export const taskState = {
    subscribe: store.subscribe,

    async load() {
        store.update((s) => ({ ...s, loading: true, error: '' }));
        try {
            const res = await fetch('/api/tasks', {
                headers: { Accept: 'application/json' },
            });
            if (!res.ok) throw new Error(`HTTP ${res.status}`);
            const data = await res.json();
            store.update((s) => ({
                ...s,
                tasks: data.tasks || [],
                summary: data.summary || s.summary,
                loading: false,
            }));

            // Initialise the CRDT bridge after the initial data loads
            this.initCrdt();
        } catch (e) {
            store.update((s) => ({ ...s, loading: false, error: e.message }));
        }
    },

    async initCrdt(topic = 'tasks:shared') {
        store.update((s) => ({ ...s, activeBoardTopic: topic }));
        await taskCrdtBridge.init(
            topic,
            (remoteTask) => this.applyRemoteChange(remoteTask),
            (uuid) => this.applyRemoteDelete(uuid)
        );
        store.update((s) => ({ ...s, crdtReady: taskCrdtBridge.isReady }));
    },

    async applyRemoteChange(remoteTask) {
        if (!remoteTask || !remoteTask.uuid) return;

        store.update((s) => {
            const existingIdx = s.tasks.findIndex((t) => t.uuid === remoteTask.uuid);
            let updatedList;

            if (existingIdx >= 0) {
                updatedList = s.tasks.map((t, idx) => {
                    if (idx === existingIdx) {
                        return { ...t, ...remoteTask };
                    }
                    return t;
                });
            } else {
                updatedList = [remoteTask, ...s.tasks];
            }

            const doneCount = updatedList.filter((t) => t.status === 'done').length;
            const inProgressCount = updatedList.filter((t) => t.status === 'in_progress').length;
            const todoCount = updatedList.filter((t) => t.status === 'todo').length;

            return {
                ...s,
                tasks: updatedList,
                summary: {
                    total: updatedList.length,
                    todo: todoCount,
                    in_progress: inProgressCount,
                    done: doneCount,
                },
            };
        });

        // Background reconciliation to local SQLite
        try {
            await fetch('/api/tasks/sync-remote', {
                method: 'POST',
                headers: {
                    'Content-Type': 'application/json',
                    Accept: 'application/json',
                },
                body: JSON.stringify(remoteTask),
            });
        } catch {
            // Disk reconciliation failure is non-fatal
        }
    },

    applyRemoteDelete(uuid) {
        if (!uuid) return;

        store.update((s) => {
            const tasks = s.tasks.filter((t) => t.uuid !== uuid);
            return {
                ...s,
                tasks,
                summary: {
                    total: tasks.length,
                    todo: tasks.filter((t) => t.status === 'todo').length,
                    in_progress: tasks.filter((t) => t.status === 'in_progress').length,
                    done: tasks.filter((t) => t.status === 'done').length,
                },
            };
        });
    },

    async create(payload) {
        try {
            const res = await fetch('/api/tasks', {
                method: 'POST',
                headers: {
                    'Content-Type': 'application/json',
                    Accept: 'application/json',
                },
                body: JSON.stringify(payload),
            });
            if (!res.ok) throw new Error(`HTTP ${res.status}`);
            const newTask = await res.json();
            store.update((s) => ({
                ...s,
                tasks: [newTask, ...s.tasks],
                summary: {
                    ...s.summary,
                    total: s.summary.total + 1,
                    todo: s.summary.todo + 1,
                },
            }));

            // Broadcast the change to the Automerge doc
            taskCrdtBridge.broadcastTask(newTask);

            return newTask;
        } catch (e) {
            store.update((s) => ({ ...s, error: e.message }));
            throw e;
        }
    },

    async toggle(id) {
        try {
            const res = await fetch(`/api/tasks/${id}/toggle`, {
                method: 'POST',
                headers: { Accept: 'application/json' },
            });
            if (!res.ok) throw new Error(`HTTP ${res.status}`);
            const updated = await res.json();
            store.update((s) => {
                const tasks = s.tasks.map((t) => (t.id === id ? updated : t));
                const doneCount = tasks.filter((t) => t.status === 'done').length;
                const inProgressCount = tasks.filter((t) => t.status === 'in_progress').length;
                const todoCount = tasks.filter((t) => t.status === 'todo').length;
                return {
                    ...s,
                    tasks,
                    summary: {
                        total: tasks.length,
                        todo: todoCount,
                        in_progress: inProgressCount,
                        done: doneCount,
                    },
                };
            });

            // Broadcast to CRDT
            taskCrdtBridge.broadcastTask(updated);
        } catch (e) {
            store.update((s) => ({ ...s, error: e.message }));
        }
    },

    async updateStatus(id, newStatus) {
        try {
            const res = await fetch(`/api/tasks/${id}`, {
                method: 'PUT',
                headers: {
                    'Content-Type': 'application/json',
                    Accept: 'application/json',
                },
                body: JSON.stringify({ status: newStatus }),
            });
            if (!res.ok) throw new Error(`HTTP ${res.status}`);
            const updated = await res.json();
            store.update((s) => {
                const tasks = s.tasks.map((t) => (t.id === id ? updated : t));
                const doneCount = tasks.filter((t) => t.status === 'done').length;
                const inProgressCount = tasks.filter((t) => t.status === 'in_progress').length;
                const todoCount = tasks.filter((t) => t.status === 'todo').length;
                return {
                    ...s,
                    tasks,
                    summary: {
                        total: tasks.length,
                        todo: todoCount,
                        in_progress: inProgressCount,
                        done: doneCount,
                    },
                };
            });

            // Broadcast the column move to CRDT
            taskCrdtBridge.broadcastTask(updated);
        } catch (e) {
            store.update((s) => ({ ...s, error: e.message }));
        }
    },

    async remove(id) {
        const currentTasks = store;
        let targetUuid = null;
        store.subscribe((s) => {
            const found = s.tasks.find((t) => t.id === id);
            if (found) targetUuid = found.uuid;
        })();

        try {
            const res = await fetch(`/api/tasks/${id}`, {
                method: 'DELETE',
                headers: { Accept: 'application/json' },
            });
            if (!res.ok) throw new Error(`HTTP ${res.status}`);
            store.update((s) => {
                const tasks = s.tasks.filter((t) => t.id !== id);
                return {
                    ...s,
                    tasks,
                    summary: {
                        total: tasks.length,
                        todo: tasks.filter((t) => t.status === 'todo').length,
                        in_progress: tasks.filter((t) => t.status === 'in_progress').length,
                        done: tasks.filter((t) => t.status === 'done').length,
                    },
                };
            });

            // Broadcast the deletion to CRDT
            if (targetUuid) {
                taskCrdtBridge.broadcastDelete(targetUuid);
            }
        } catch (e) {
            store.update((s) => ({ ...s, error: e.message }));
        }
    },

    async delegate(id, peer, instructions = '') {
        try {
            const res = await fetch(`/api/tasks/${id}/delegate`, {
                method: 'POST',
                headers: {
                    'Content-Type': 'application/json',
                    Accept: 'application/json',
                },
                body: JSON.stringify({ peer, instructions }),
            });
            if (!res.ok) throw new Error(`HTTP ${res.status}`);
            const result = await res.json();
            if (result.task) {
                store.update((s) => ({
                    ...s,
                    tasks: s.tasks.map((t) => (t.id === id ? result.task : t)),
                }));
                taskCrdtBridge.broadcastTask(result.task);
            }
            return result;
        } catch (e) {
            store.update((s) => ({ ...s, error: e.message }));
            throw e;
        }
    },

    setFilter(filter) {
        store.update((s) => ({ ...s, filter }));
    },

    setSearch(search) {
        store.update((s) => ({ ...s, search }));
    },

    setView(activeView) {
        store.update((s) => ({ ...s, activeView }));
    },
};

export const filteredTasks = derived(taskState, ($s) => {
    let list = $s.tasks;
    if ($s.filter !== 'all') {
        list = list.filter((t) => t.status === $s.filter);
    }
    if ($s.search.trim()) {
        const q = $s.search.toLowerCase();
        list = list.filter((t) => (t.title && t.title.toLowerCase().includes(q)) || (t.description && t.description.toLowerCase().includes(q)));
    }
    return list;
});
