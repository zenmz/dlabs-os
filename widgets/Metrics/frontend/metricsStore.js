import { writable } from 'svelte/store';
import manifest from '../manifest.json';

// one shared SSE connection for all metric widgets; port comes from manifest.daemon.port (same source DaemonManager uses)
const DAEMON_PORT = manifest?.daemon?.port ?? 3030;
const DEFAULT_BASE = `http://127.0.0.1:${DAEMON_PORT}`;
const RECONNECT_DELAY = 5000;

// browser talks to metricsd directly; in Docker multi-peer the mapped host port comes from /api/metrics/info
let daemonBase = DEFAULT_BASE;
let baseResolved = null;

export function resolveDaemonBase() {
    if (baseResolved) return baseResolved;
    baseResolved = fetch('/api/metrics/info', { credentials: 'same-origin' })
        .then((r) => (r.ok ? r.json() : null))
        .then((info) => {
            if (info?.daemon_base) daemonBase = String(info.daemon_base).replace(/\/$/, '');
            return daemonBase;
        })
        .catch(() => daemonBase);
    return baseResolved;
}

export function getDaemonBase() {
    return daemonBase;
}

function createMetricsStore() {
    const { subscribe, update } = writable({
        online: false,
        model: null,
        cores: null,
        cpu: null,
        perCpu: [],
        ram: null,
        swap: null,
        disk: null,
    });

    let es = null;
    let reconnectTimer = null;
    let started = false;

    function applySample(sample) {
        update((s) => ({
            ...s,
            online: true,
            cpu: sample?.cpu_pct ?? s.cpu,
            perCpu: Array.isArray(sample?.per_cpu_pct) ? sample.per_cpu_pct : s.perCpu,
            ram: sample?.ram ?? s.ram,
            swap: sample?.swap ?? s.swap,
            disk: sample?.disk ?? s.disk,
        }));
    }

    function loadInfo() {
        fetch(daemonBase + '/info')
            .then((r) => (r.ok ? r.json() : Promise.reject(r.status)))
            .then((info) => update((s) => ({ ...s, model: info?.model ?? null, cores: info?.cores ?? null })))
            .catch(() => {});
    }

    function loadSnapshot() {
        fetch(daemonBase + '/snapshot')
            .then((r) => (r.ok ? r.json() : Promise.reject(r.status)))
            .then(applySample)
            .catch(() => {});
    }

    function openStream() {
        if (es) { es.close(); es = null; }
        const evtSrc = new EventSource(daemonBase + '/stream');
        es = evtSrc;
        evtSrc.onmessage = (e) => {
            try { applySample(JSON.parse(e.data)); } catch (_) {}
        };
        evtSrc.onerror = () => {
            update((s) => ({ ...s, online: false }));
            evtSrc.close();
            es = null;
            reconnectTimer = setTimeout(openStream, RECONNECT_DELAY);
        };
    }

    function start() {
        if (started) return;
        started = true;
        resolveDaemonBase().then(() => {
            loadInfo();
            loadSnapshot();
            openStream();
        });
    }

    return { subscribe, start };
}

export const metrics = createMetricsStore();
