// Synthesized so no audio asset ships; browsers keep the context suspended until a user gesture unlocks it.
let ctx = null;

function audioCtx() {
    if (ctx) return ctx;
    try {
        const AC = window.AudioContext || window.webkitAudioContext;
        ctx = AC ? new AC() : null;
    } catch (_) {
        ctx = null;
    }
    return ctx;
}

export function unlockNotifySound() {
    const c = audioCtx();
    if (c && c.state === 'suspended') c.resume().catch(() => {});
}

function tone(c, freq, start, dur, gainVal) {
    const g = c.createGain();
    g.gain.setValueAtTime(0.0001, start);
    g.gain.exponentialRampToValueAtTime(gainVal, start + 0.02);
    g.gain.exponentialRampToValueAtTime(0.0001, start + dur);
    g.connect(c.destination);
    const o = c.createOscillator();
    o.type = 'sine';
    o.frequency.value = freq;
    o.connect(g);
    o.start(start);
    o.stop(start + dur);
    o.onended = () => { try { g.disconnect(); } catch (_) {} };
}

export function playMessageTone() {
    const c = audioCtx();
    if (!c) return;
    if (c.state === 'suspended') c.resume().catch(() => {});
    const t0 = c.currentTime + 0.01;
    tone(c, 880, t0, 0.14, 0.06);
    tone(c, 1320, t0 + 0.12, 0.18, 0.05);
}
