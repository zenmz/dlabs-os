// One mounted App per window container; kernels before 1.5.0 call unmount() without one, so the latest mount is taken.
export function createInstanceMap({ unmount }) {
    const byContainer = new Map();

    return {
        add(container, instance) {
            const previous = byContainer.get(container);
            byContainer.delete(container);
            if (previous !== undefined) unmount(previous);
            byContainer.set(container, instance);
        },
        release(container) {
            const previous = byContainer.get(container);
            byContainer.delete(container);
            if (previous !== undefined) unmount(previous);
        },
        take(container) {
            const key = container === undefined ? [...byContainer.keys()].pop() : container;
            if (key === undefined || !byContainer.has(key)) return undefined;
            const instance = byContainer.get(key);
            byContainer.delete(key);
            return instance;
        },
        get size() {
            return byContainer.size;
        },
    };
}
