import { writable } from 'svelte/store';

function createSystemHealthStore() {
    const { subscribe, set, update } = writable({
        daemons: [],
        system: null,
        summary: { total: 0, running: 0, failed: 0, stopped: 0 },
        runnerInstalled: false,
        runnerOnline: false,
        runnerUrl: '',
        loading: false,
        error: null,
        isModalOpen: false,
        selectedSlug: null,
        logs: [],
        logsLoading: false,
        logsError: null,
    });

    let pollInterval = null;

    async function fetchStatus() {
        update((s) => ({ ...s, loading: true, error: null }));
        try {
            const res = await fetch('/api/workspace/system/daemons', {
                headers: { 'X-Requested-With': 'XMLHttpRequest' },
            });
            if (!res.ok) {
                throw new Error(`HTTP ${res.status}: daemon status request failed`);
            }
            const data = await res.json();
            update((s) => ({
                ...s,
                daemons: data.daemons || [],
                system: data.system || null,
                summary: data.summary || { total: 0, running: 0, failed: 0, stopped: 0 },
                runnerInstalled: Boolean(data.runner_installed),
                runnerOnline: Boolean(data.runner_online),
                runnerUrl: data.runner_url || '',
                loading: false,
                error: null,
            }));
        } catch (err) {
            update((s) => ({ ...s, loading: false, error: err.message }));
        }
    }

    async function fetchLogs(slug, tail = 200) {
        update((s) => ({ ...s, selectedSlug: slug, logsLoading: true, logs: [], logsError: null }));
        try {
            const res = await fetch(`/api/workspace/system/daemons/${encodeURIComponent(slug)}/logs?tail=${tail}`, {
                headers: { 'X-Requested-With': 'XMLHttpRequest' },
            });
            if (!res.ok) {
                throw Object.assign(new Error(`HTTP ${res.status}`), { status: res.status });
            }
            const data = await res.json();
            update((s) => ({
                ...s,
                logs: data.lines || [],
                logsLoading: false,
            }));
        } catch (err) {
            update((s) => ({
                ...s,
                logsError: { status: err.status ?? null, message: err.message },
                logsLoading: false,
            }));
        }
    }

    async function restartDaemon(slug, reason = 'Restart manual dari Desktop') {
        try {
            const res = await fetch(`/api/workspace/system/daemons/${encodeURIComponent(slug)}/action`, {
                method: 'POST',
                headers: {
                    'Content-Type': 'application/json',
                    'X-Requested-With': 'XMLHttpRequest',
                },
                body: JSON.stringify({ action: 'restart', reason }),
            });
            const data = await res.json();
            if (!res.ok || !data.ok) {
                throw new Error(data.error || '');
            }
            await fetchStatus();
            return { ok: true, data };
        } catch (err) {
            return { ok: false, error: err.message || null };
        }
    }

    function openModal(defaultSlug = null) {
        update((s) => ({ ...s, isModalOpen: true, selectedSlug: defaultSlug }));
        fetchStatus();
        if (defaultSlug) {
            fetchLogs(defaultSlug);
        }
        if (!pollInterval) {
            pollInterval = setInterval(fetchStatus, 4000);
        }
    }

    function closeModal() {
        if (pollInterval) {
            clearInterval(pollInterval);
            pollInterval = null;
        }
        update((s) => ({ ...s, isModalOpen: false, selectedSlug: null, logs: [] }));
    }

    return {
        subscribe,
        fetchStatus,
        fetchLogs,
        restartDaemon,
        openModal,
        closeModal,
    };
}

export const systemHealthStore = createSystemHealthStore();
