import { writable } from 'svelte/store';

function shallowEqual(a, b) {
    if (a === b) return true;
    if (!a || !b || typeof a !== 'object' || typeof b !== 'object') return false;
    const keys = Object.keys(a);
    return keys.length === Object.keys(b).length && keys.every((key) => a[key] === b[key]);
}

// Back/forward stack behind PageHeader's `< | >` pill; a plain store so legacy and runes components can both subscribe.
export function createNavHistory(initial, { same = shallowEqual, limit = 50 } = {}) {
    let entries = [initial];
    let index = 0;

    const snapshot = () => ({ current: entries[index], canBack: index > 0, canForward: index < entries.length - 1 });
    const { subscribe, set } = writable(snapshot());
    const emit = () => set(snapshot());

    return {
        subscribe,
        push(entry) {
            if (same(entries[index], entry)) return;
            entries = [...entries.slice(0, index + 1), entry].slice(-limit);
            index = entries.length - 1;
            emit();
        },
        replace(entry) {
            entries = entries.map((e, i) => (i === index ? entry : e));
            emit();
        },
        back() {
            if (index === 0) return;
            index -= 1;
            emit();
        },
        forward() {
            if (index >= entries.length - 1) return;
            index += 1;
            emit();
        },
    };
}
