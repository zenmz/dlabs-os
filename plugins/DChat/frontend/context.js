import { getContext, setContext } from 'svelte';

// Shared DChat context: avoids prop-drilling store/svc/ctx through every component level.
// DIALOG components (ctx.ui.dialog) mount in a portal OUTSIDE this tree, so they receive data via props.
const KEY = Symbol('dchat');

export function provideDchat(value) {
    setContext(KEY, value);
}

export function useDchat() {
    const c = getContext(KEY);
    if (!c) {
        throw new Error('useDchat() dipanggil di luar <App> DChat (atau di dalam dialog portal — pakai props di sana).');
    }
    return c;
}
