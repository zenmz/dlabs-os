import { writable } from 'svelte/store';
import manifest from '../manifest.json';

// one shared SSE connection for every metrics surface; port comes from manifest.daemon.port (same source DaemonManager uses)
const DAEMON_PORT = manifest?.daemon?.port ?? 3030;
const DEFAULT_BASE = `http://127.0.0.1:${DAEMON_PORT}`;
const TREND_POINTS = 60;
const BACKOFF_MS = [1000, 2000, 5000, 10000];
// a hidden tab keeps the stream this long, so quick tab switches do not reconnect; after it the daemon drops to its idle cadence
const HIDDEN_GRACE_MS = 30000;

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

function getJSON(path) {
    return resolveDaemonBase()
        .then((base) => fetch(base + path))
        .then((r) => (r.ok ? r.json() : Promise.reject(new Error(`metricsd ${r.status}`))));
}

/** Persisted history buckets for a range such as "1h", "24h", "7d" (the daemon picks ~300 points). */
export function fetchHistory(range) {
    return getJSON(`/history?range=${encodeURIComponent(range)}`).then((rows) => (Array.isArray(rows) ? rows : []));
}

/** Threshold events overlapping the range, newest first. */
export function fetchEvents(range) {
    return getJSON(`/events?range=${encodeURIComponent(range)}`).then((rows) => (Array.isArray(rows) ? rows : []));
}

const emptyTrend = () => ({ ts: [], cpu: [], ram: [], swap: [], ramUsed: [], swapUsed: [], disk: [], rx: [], tx: [] });

function append(list, value) {
    const next = list.length >= TREND_POINTS ? list.slice(1) : list.slice();
    next.push(value);
    return next;
}

function createMetricsStore() {
    const { subscribe, update } = writable({
        online: false,
        model: null,
        cores: null,
        intervalMs: null,
        procsSupported: null,
        cpu: null,
        perCpu: [],
        ram: null,
        swap: null,
        disk: null,
        net: null,
        ifaces: [],
        procs: null,
        updatedAt: null,
        trend: emptyTrend(),
        // per-interface live rx/tx aligned with trend.ts; only filled by the detail stream
        ifaceTrend: {},
        // last TREND_POINTS values per core (index = core); only the detail stream carries per-core data
        coreTrend: [],
        coreTs: 0,
    });

    let es = null;
    let started = false;
    let users = 0;
    let paused = false;
    let detailRefs = 0;
    let retry = 0;
    let reconnectTimer = null;
    let hiddenTimer = null;

    function pushTrend(s, sample) {
        const trend = {
            ts: append(s.trend.ts, sample.ts * 1000),
            cpu: append(s.trend.cpu, sample.cpu_pct ?? null),
            ram: append(s.trend.ram, sample.ram?.pct ?? null),
            swap: append(s.trend.swap, sample.swap?.pct ?? null),
            ramUsed: append(s.trend.ramUsed, sample.ram?.used ?? null),
            swapUsed: append(s.trend.swapUsed, sample.swap?.used ?? null),
            disk: append(s.trend.disk, sample.disk?.pct ?? null),
            rx: append(s.trend.rx, sample.net?.rx_bps ?? null),
            tx: append(s.trend.tx, sample.net?.tx_bps ?? null),
        };
        let ifaceTrend = s.ifaceTrend;
        if (Array.isArray(sample.net?.ifaces)) {
            const byName = Object.fromEntries(sample.net.ifaces.map((i) => [i.name, i]));
            ifaceTrend = {};
            for (const name of new Set([...Object.keys(s.ifaceTrend), ...Object.keys(byName)])) {
                const prev = s.ifaceTrend[name] ?? { rx: s.trend.ts.map(() => null), tx: s.trend.ts.map(() => null) };
                ifaceTrend[name] = { rx: append(prev.rx, byName[name]?.rx_bps ?? null), tx: append(prev.tx, byName[name]?.tx_bps ?? null) };
            }
        }
        return { trend, ifaceTrend };
    }

    function pushCores(coreTrend, perCore) {
        if (!Array.isArray(perCore)) return coreTrend;
        return perCore.map((v, i) => append(coreTrend[i] ?? [], v));
    }

    function applySample(sample) {
        if (!sample || typeof sample.ts !== 'number') return;
        update((s) => {
            // a reconnect replays the latest sample first; do not plot it twice
            const fresh = s.trend.ts[s.trend.ts.length - 1] !== sample.ts * 1000;
            return {
                ...s,
                online: true,
                cpu: sample.cpu_pct ?? s.cpu,
                perCpu: Array.isArray(sample.per_cpu_pct) ? sample.per_cpu_pct : s.perCpu,
                ram: sample.ram ?? s.ram,
                swap: sample.swap ?? s.swap,
                disk: sample.disk ?? s.disk,
                net: sample.net ?? s.net,
                ifaces: Array.isArray(sample.net?.ifaces) ? sample.net.ifaces : s.ifaces,
                procs: sample.procs ?? (detailRefs > 0 ? s.procs : null),
                updatedAt: sample.ts,
                ...(fresh ? pushTrend(s, sample) : {}),
                ...(Array.isArray(sample.per_cpu_pct) && sample.ts > s.coreTs ? { coreTrend: pushCores(s.coreTrend, sample.per_cpu_pct), coreTs: sample.ts } : {}),
            };
        });
    }

    function loadInfo() {
        getJSON('/info')
            .then((info) => update((s) => ({ ...s, model: info?.model ?? null, cores: info?.cores ?? null, intervalMs: info?.interval_ms ?? null, procsSupported: info?.processes ?? null })))
            .catch(() => {});
    }

    // seed sparklines from the daemon's in-memory ring so the rail is not empty for the first minute
    function loadTrend() {
        getJSON('/history')
            .then((rows) => {
                if (!Array.isArray(rows) || rows.length === 0) return;
                // the ring can still hold idle-cadence (60 s) samples; mixing them with 1 s ticks would stretch the sparkline
                const newest = rows[rows.length - 1].ts;
                const recent = rows.filter((r) => r.ts > newest - TREND_POINTS);
                update((s) => {
                    let next = { ...s, trend: emptyTrend(), ifaceTrend: {} };
                    for (const row of recent.slice(-TREND_POINTS)) next = { ...next, ...pushTrend(next, { ...row, net: { ...row.net, ifaces: undefined } }) };
                    return next;
                });
            })
            .catch(() => {});
    }

    // the daemon ring keeps per-core values, so the per-core charts open with history instead of an empty minute
    function loadCoreTrend() {
        getJSON('/history')
            .then((rows) => {
                if (!Array.isArray(rows) || rows.length === 0 || detailRefs === 0) return;
                const newest = rows[rows.length - 1].ts;
                const recent = rows.filter((r) => r.ts > newest - TREND_POINTS && Array.isArray(r.per_cpu_pct));
                update((s) => {
                    // history first, then any live samples that arrived while it loaded
                    let coreTrend = [];
                    let coreTs = 0;
                    for (const row of recent) {
                        coreTrend = pushCores(coreTrend, row.per_cpu_pct);
                        coreTs = row.ts;
                    }
                    const liveTail = s.coreTs > coreTs ? Math.min(s.coreTs - coreTs, s.coreTrend[0]?.length ?? 0) : 0;
                    if (liveTail) coreTrend = coreTrend.map((vals, i) => [...vals, ...(s.coreTrend[i] ?? []).slice(-liveTail)].slice(-TREND_POINTS));
                    return { ...s, coreTrend, coreTs: Math.max(coreTs, s.coreTs) };
                });
            })
            .catch(() => {});
    }

    function closeStream() {
        clearTimeout(reconnectTimer);
        reconnectTimer = null;
        es?.close();
        es = null;
    }

    function openStream() {
        closeStream();
        if (paused) return;
        const source = new EventSource(daemonBase + (detailRefs > 0 ? '/stream?detail=1' : '/stream'));
        es = source;
        source.onopen = () => {
            retry = 0;
        };
        source.onmessage = (e) => {
            try {
                applySample(JSON.parse(e.data));
            } catch (_) {}
        };
        source.onerror = () => {
            if (es !== source) return;
            update((s) => ({ ...s, online: false }));
            closeStream();
            reconnectTimer = setTimeout(openStream, BACKOFF_MS[Math.min(retry++, BACKOFF_MS.length - 1)]);
        };
    }

    function onVisibility() {
        if (document.hidden) {
            clearTimeout(hiddenTimer);
            hiddenTimer = setTimeout(() => {
                paused = true;
                closeStream();
            }, HIDDEN_GRACE_MS);
            return;
        }
        clearTimeout(hiddenTimer);
        if (paused) {
            paused = false;
            loadTrend();
            openStream();
        }
    }

    /** Every surface calls start() on mount and the returned stop() on destroy; the stream closes when the last one leaves. */
    function start() {
        users++;
        if (!started) {
            started = true;
            paused = false;
            document.addEventListener('visibilitychange', onVisibility);
            // a surface mounted in a background tab must arm the hidden-tab pause too
            if (document.hidden) onVisibility();
            resolveDaemonBase().then(() => {
                if (!started) return;
                loadInfo();
                loadTrend();
                openStream();
            });
        }
        let stopped = false;
        return () => {
            if (stopped) return;
            stopped = true;
            users--;
            if (users > 0) return;
            started = false;
            clearTimeout(hiddenTimer);
            document.removeEventListener('visibilitychange', onVisibility);
            closeStream();
            update((s) => ({ ...s, online: false }));
        };
    }

    // reopen only a live (or retrying) connection; a stream still waiting on resolveDaemonBase picks the mode up when it opens
    function reopen() {
        if (started && !paused && (es || reconnectTimer)) openStream();
    }

    // the System Monitor window asks for per-core, interfaces and processes; the rail stays on the lean stream
    function requestDetail() {
        detailRefs++;
        if (detailRefs === 1) {
            loadCoreTrend();
            reopen();
        }
        let released = false;
        return () => {
            if (released) return;
            released = true;
            detailRefs--;
            if (detailRefs === 0) {
                // the lean stream carries no interfaces, so per-interface trends would drift out of line with trend.ts
                update((s) => ({ ...s, procs: null, ifaces: [], ifaceTrend: {}, coreTrend: [], coreTs: 0 }));
                reopen();
            }
        };
    }

    return { subscribe, start, requestDetail, loadInfo };
}

export const metrics = createMetricsStore();
