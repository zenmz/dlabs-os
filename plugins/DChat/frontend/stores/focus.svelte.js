// stores/focus.svelte.js — Fokus window JUJUR untuk read-receipt.
//
// "Dibaca" hanya saat user BENAR-BENAR melihat percakapan = (1) window DChat paling atas &
// terlihat (windowFocused kernel — perhitungkan sistem space) DAN (2) tab/OS browser fokus
// (visibilityState + document.hasFocus). windowActive = keduanya.
//
// onActive dipanggil saat blur→fokus (flushRead). onInactive (opsional) saat fokus→blur
// (dipakai PiP call). Dikonsumsi imperatif (getter di event handler), bukan di template.

import { windowFocused } from '@dlabsos/kernel/desktop/windowStore.js';

export function createFocusStore(windowId) {
    // Default JUJUR: anggap TIDAK fokus sampai kernel konfirmasi (under-report drpd bocor receipt).
    let kernelFocused = $state(false);
    let browserFocused = $state(true);

    const active = () => kernelFocused && browserFocused;

    let onActive = null, onInactive = null, prevActive = false, unsubFocus = null;

    function recompute() {
        const now = active();
        if (now && !prevActive) onActive?.();
        if (!now && prevActive) onInactive?.();
        prevActive = now;
    }
    function syncBrowser() {
        browserFocused = document.visibilityState === 'visible' && document.hasFocus();
        recompute();
    }

    return {
        get kernelFocused() { return kernelFocused; },
        get browserFocused() { return browserFocused; },
        get windowActive() { return active(); },

        /** Percakapan benar-benar "dilihat" = window aktif DAN topic itu yang terbuka. */
        isViewing(topic, currentTopic) {
            return active() && topic === currentTopic;
        },

        start(onActiveCb, onInactiveCb) {
            onActive = onActiveCb;
            onInactive = onInactiveCb;
            if (windowId != null) {
                unsubFocus = windowFocused(windowId).subscribe((v) => { kernelFocused = v; recompute(); });
            }
            syncBrowser();
            window.addEventListener('focus', syncBrowser);
            window.addEventListener('blur', syncBrowser);
            document.addEventListener('visibilitychange', syncBrowser);
        },
        stop() {
            if (unsubFocus) unsubFocus();
            window.removeEventListener('focus', syncBrowser);
            window.removeEventListener('blur', syncBrowser);
            document.removeEventListener('visibilitychange', syncBrowser);
        },
    };
}
