// Kernel logging: the single source for `console.warn('[module] message', err)` so failures of server-side state writes leave a searchable trace without bothering the user (no toast).

export function warn(scope, message, error) {
    console.warn(`[${scope}] ${message}`, error);
}

// Replaces a one-line `.catch(() => {})`; returns a function so it can be passed straight to `.catch()`.
export function swallow(scope, message) {
    return (error) => warn(scope, message, error);
}

// Wraps listener callbacks: an exception in `fn` must not break the caller, nor vanish silently.
export function safeCall(scope, fn, arg) {
    try {
        fn(arg);
    } catch (error) {
        warn(scope, 'listener error', error);
    }
}
