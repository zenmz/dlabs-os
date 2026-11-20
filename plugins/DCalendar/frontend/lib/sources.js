// Read-only schedule items that installed packages publish through the core ScheduleSources registry.
import { addDays } from './time.js';

const BASE = '/api/agent-mesh/schedule/sources';
export const SLOW_MS = 2000;

async function getJson(url) {
    const res = await fetch(url, { headers: { Accept: 'application/json' } });
    const data = await res.json().catch(() => null);
    if (!res.ok) {
        const err = new Error(data?.message || `sources ${res.status}`);
        err.status = res.status;
        throw err;
    }
    return data;
}

export async function listSources() {
    return (await getJson(BASE)).items ?? [];
}

export async function sourceItems(id, from, to) {
    return getJson(`${BASE}/${encodeURIComponent(id)}?from=${encodeURIComponent(from)}&to=${encodeURIComponent(to)}`);
}

// Shapes a source item like an occurrence so the views can place it; `source` marks it read-only.
export function toOccurrence(sourceId, item) {
    const base = { id: `${sourceId}:${item.ref}`, title: item.status === 'done' ? `✓ ${item.title}` : item.title, show_as: 'free', source: sourceId, item };
    if (item.due_date) {
        return { ...base, all_day: true, start_date: item.due_date, end_date: addDays(item.due_date, 1) };
    }
    if (item.all_day) {
        const start = item.starts_at.slice(0, 10);
        const last = (item.ends_at ?? item.starts_at).slice(0, 10);
        return { ...base, all_day: true, start_date: start, end_date: addDays(last < start ? start : last, 1) };
    }
    const end = item.ends_at ?? new Date(Date.parse(item.starts_at) + 30 * 60000).toISOString();
    return { ...base, all_day: false, start: item.starts_at, end };
}

// Where a click on a source item goes: an explicit plugin in open_intent, else the package that owns the source id.
export function openTarget(occ) {
    const intent = occ.item?.open_intent ?? {};
    return { pluginSlug: intent.plugin ?? intent.slug ?? occ.source.split('.')[0], args: intent.args ?? {} };
}

// Core task deadlines open only through the kernel's intent routing; without it callers say where to find them.
export const CORE_TASKS = 'core.tasks';

let manifests = null;

// openWindow needs the target's title and size, which only its manifest knows; one fetch per page.
export async function openSourceItem(ctx, occ) {
    // the kernel routes intents (core.tasks to the task dialog, plugin slugs to windows); older kernels fall through
    if (ctx.openIntent?.(occ.item?.open_intent ?? {}) === true) return true;
    const target = openTarget(occ);
    if (target.pluginSlug === CORE_TASKS) return CORE_TASKS;
    manifests ??= fetch('/api/plugins', { headers: { Accept: 'application/json' } }).then((r) => (r.ok ? r.json() : [])).catch(() => []);
    const m = (await manifests).find((x) => x.slug === target.pluginSlug);
    if (!m) return false;
    ctx.openWindow({ pluginSlug: m.slug, title: m.name, width: m.width, height: m.height, args: target.args });
    return true;
}
