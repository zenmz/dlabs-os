// Honest window focus for read receipts: "read" only when the user REALLY sees the conversation = (1) the DChat window is topmost and visible (kernel windowFocused, space-aware) AND (2) the browser tab/OS has focus (visibilityState + document.hasFocus). windowActive = both.
// onActive fires on blur→focus (flushRead); optional onInactive on focus→blur (used by the PiP call). Consumed imperatively (getters in event handlers), not in templates.

import { windowFocused } from '@dlabsos/kernel/desktop/windowStore.js';

export function createFocusStore(windowId) {
    // Honest default: assume NOT focused until the kernel confirms (under-report rather than leak a receipt).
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

        /** A conversation is "seen" = window active AND that topic is open. */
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
