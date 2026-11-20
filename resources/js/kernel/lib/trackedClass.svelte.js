// Consumer class functions (rowClass/cellClass) run in $effect so the state they read is tracked; legacy template expressions wrap calls in untrack.
export function trackedClass(node, params) {
    let current = $state.raw(params);
    let applied = [];

    const stop = $effect.root(() => {
        $effect(() => {
            const fn = current?.fn;
            const next = fn ? String(fn(...(current.args ?? [])) || '').split(/\s+/).filter(Boolean) : [];
            for (const cls of applied) if (!next.includes(cls)) node.classList.remove(cls);
            for (const cls of next) node.classList.add(cls);
            applied = next;
        });
    });

    return {
        update(nextParams) {
            current = nextParams;
        },
        destroy: stop,
    };
}
