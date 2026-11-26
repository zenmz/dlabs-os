const BYTE_UNITS = ['B', 'KB', 'MB', 'GB', 'TB'];

// thresholds shared by the rail tiles, the window and the daemon's alert defaults
export const WARN_PCT = 75;
export const HIGH_PCT = 90;

/** Tone + status label for a percentage; null = no sample yet. */
export function statusFor(pct, { warn = WARN_PCT, high = HIGH_PCT } = {}) {
    if (pct === null || pct === undefined) return { labelKey: 'metrics.status.waiting', tone: 'neutral', state: 'neutral' };
    if (pct >= high) return { labelKey: 'metrics.status.high', tone: 'danger', state: 'danger' };
    if (pct >= warn) return { labelKey: 'metrics.status.busy', tone: 'warn', state: 'warn' };
    return { labelKey: 'metrics.status.optimal', tone: 'success', state: 'success' };
}

/** Bytes as { value, unit } (1024-based) so tiles can render the unit smaller. */
export function splitBytes(bytes, digits = 1) {
    if (bytes === null || bytes === undefined || !Number.isFinite(bytes)) return { value: '—', unit: '' };
    let v = Math.max(0, bytes);
    let i = 0;
    while (v >= 1024 && i < BYTE_UNITS.length - 1) {
        v /= 1024;
        i++;
    }
    return { value: v.toFixed(i === 0 ? 0 : v >= 100 ? 0 : digits), unit: BYTE_UNITS[i] };
}

export function formatBytes(bytes, digits = 1) {
    const { value, unit } = splitBytes(bytes, digits);
    return unit ? `${value} ${unit}` : value;
}

export function splitRate(bps) {
    const { value, unit } = splitBytes(bps);
    return { value, unit: unit ? `${unit}/s` : '' };
}

export function formatRate(bps) {
    const { value, unit } = splitRate(bps);
    return unit ? `${value} ${unit}` : value;
}

export function formatPct(pct, digits = 0) {
    return pct === null || pct === undefined ? '—' : Number(pct).toFixed(digits);
}

/** Duration in seconds as a compact "1h 5m" / "3m" / "40s". */
export function formatDuration(secs) {
    const s = Math.max(0, Math.round(secs));
    const h = Math.floor(s / 3600);
    const m = Math.floor((s % 3600) / 60);
    if (h) return m ? `${h}h ${m}m` : `${h}h`;
    if (m) return `${m}m`;
    return `${s}s`;
}
