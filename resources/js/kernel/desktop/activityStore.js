import { writable } from 'svelte/store';

const initialState = {
    activities: [],
    summary: {
        total: 0,
        by_actor: { agent: 0, user: 0, system: 0 },
        by_entity: { workflow: 0, task: 0, artifact: 0, p2p: 0 },
        by_severity: { info: 0, success: 0, warning: 0, error: 0 },
    },
    filter: {
        entity_type: '',
        actor_type: '',
        severity: '',
        entity_uuid: '',
    },
    loading: false,
    error: '',
    isModalOpen: false,
};

const store = writable(initialState);

export const activityState = {
    subscribe: store.subscribe,

    async load(customParams = {}) {
        store.update((s) => ({ ...s, loading: true, error: '' }));
        try {
            let currentFilter;
            store.subscribe((s) => currentFilter = s.filter)();
            const merged = { ...currentFilter, ...customParams };

            const query = new URLSearchParams();
            if (merged.entity_type) query.set('entity_type', merged.entity_type);
            if (merged.actor_type) query.set('actor_type', merged.actor_type);
            if (merged.severity) query.set('severity', merged.severity);
            if (merged.entity_uuid) query.set('entity_uuid', merged.entity_uuid);
            query.set('limit', '60');

            const res = await fetch(`/api/workspace/activities?${query.toString()}`, {
                headers: { Accept: 'application/json' },
            });

            if (!res.ok) throw new Error(`HTTP ${res.status}`);
            const data = await res.json();

            store.update((s) => ({
                ...s,
                activities: data.activities || [],
                summary: data.summary || s.summary,
                filter: merged,
                loading: false,
            }));
        } catch (e) {
            store.update((s) => ({ ...s, loading: false, error: e.message }));
        }
    },

    setFilter(key, value) {
        store.update((s) => ({
            ...s,
            filter: { ...s.filter, [key]: value },
        }));
        this.load();
    },

    openModal(initialFilter = {}) {
        store.update((s) => ({
            ...s,
            filter: {
                entity_type: initialFilter.entity_type || '',
                actor_type: initialFilter.actor_type || '',
                severity: initialFilter.severity || '',
                entity_uuid: initialFilter.entity_uuid || '',
            },
            isModalOpen: true,
        }));
        this.load();
    },

    closeModal() {
        store.update((s) => ({ ...s, isModalOpen: false }));
    },
};

export const activityStore = activityState;
