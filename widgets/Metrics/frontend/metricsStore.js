import { writable } from 'svelte/store';
import manifest from '../manifest.json';

// Satu koneksi SSE dipakai bareng oleh semua widget metrik (CPU, Storage,
// Memory) — daripada tiap widget buka EventSource sendiri ke daemon yang sama.
//
// Port daemon dibaca dari manifest.daemon.port — SATU sumber kebenaran yang sama
// dengan yang dipakai DaemonManager saat men-generate plist launchd (-addr :port).
// Jadi mengubah port cukup di manifest.json, frontend & daemon ikut otomatis.
const DAEMON_PORT = manifest?.daemon?.port ?? 3030;
const DEFAULT_BASE = `http://127.0.0.1:${DAEMON_PORT}`;
const RECONNECT_DELAY = 5000;

// Base daemon yang dijangkau BROWSER (fetch/SSE LANGSUNG ke metricsd, bukan lewat
// Laravel). Default = 127.0.0.1:<port> (kasus normal satu-mesin/localhost). Di Docker
// multi-peer, browser mengakses daemon lewat port host yang di-map (beda per peer),
// bukan port di dalam container — Laravel mengabarkan alamat yang benar lewat
// /api/metrics/info (env METRICS_DAEMON_BASE_PUBLIC), pola sama persis dgn P2P
// (/api/p2p/info, lihat resources/js/kernel/p2p/client.js). Diresolve sekali, dibagi
// semua konsumen (kartu rail + window System Monitor).
let daemonBase = DEFAULT_BASE;
let baseResolved = null;

/** Resolve base daemon dari server sekali; fallback ke DEFAULT_BASE kalau gagal. */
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

/** Base daemon terkini (resolved-or-default) — untuk konsumen setelah resolveDaemonBase(). */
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

    // Idempotent — widget manapun yang mount duluan yang benar-benar membuka koneksi.
    function start() {
        if (started) return;
        started = true;
        // Resolve base publik dulu (Docker multi-peer) baru konek — di kasus normal
        // fetch gagal/kosong & jatuh ke DEFAULT_BASE, tanpa penundaan berarti.
        resolveDaemonBase().then(() => {
            loadInfo();
            loadSnapshot();
            openStream();
        });
    }

    return { subscribe, start };
}

export const metrics = createMetricsStore();
