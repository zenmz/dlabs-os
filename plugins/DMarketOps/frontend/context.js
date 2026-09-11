import { getContext, setContext } from 'svelte';

const KEY = Symbol('dmarket-ops');

export function provideDmarketOps(value) {
    setContext(KEY, value);
}

export function useDmarketOps() {
    const c = getContext(KEY);
    if (!c) {
        throw new Error('useDmarketOps() dipanggil di luar <App> DMarketOps (atau di dalam dialog portal — pakai props di sana).');
    }
    return c;
}
