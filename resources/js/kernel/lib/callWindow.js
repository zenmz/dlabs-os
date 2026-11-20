// Only the chat package main window answers calls; share/peer-map windows of the same package attach no call listener.
export function isCallHandlerWindow(w, slug) {
    return w?.pluginSlug === slug && (w.instanceKey ?? null) === null;
}
