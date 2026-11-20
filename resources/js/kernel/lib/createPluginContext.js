import { getContext, setContext } from 'svelte';

// Generic Svelte context factory (Symbol key + provide/use + missing-provider guard).
// Dialog components mounted in a portal outside the App.svelte tree cannot use getContext; pass data via props.
export function createPluginContext(name) {
    const KEY = Symbol(name);

    function provide(value) {
        setContext(KEY, value);
    }

    function use() {
        const value = getContext(KEY);
        if (!value) {
            throw new Error(`Context '${name}' was called outside its provider (or inside a dialog portal; use props there).`);
        }
        return value;
    }

    return { provide, use };
}
