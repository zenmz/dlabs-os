// Hanya window utama paket chat yang menjawab panggilan; window share/peta peer milik paket yang sama tidak memasang listener call.
export function isCallHandlerWindow(w, slug) {
    return w?.pluginSlug === slug && (w.instanceKey ?? null) === null;
}
