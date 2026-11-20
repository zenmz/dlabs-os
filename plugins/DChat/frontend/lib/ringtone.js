// Call ringtone via WebAudio, no binary assets (synthesized by oscillators). Two patterns:
//   ringback → CALLER side while waiting to be answered (`phase==='ringing'`)
//   incoming → RECEIVER side on an incoming call (`phase==='incoming'`)
// Best-effort: if the autoplay policy blocks AudioContext it degrades SILENTLY. Module-level singleton: one ringtone at a time (start calls stop first).

let ctx = null;
let loopTimer = null;
let liveNodes = [];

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

function killNodes() {
    for (const n of liveNodes) {
        try { n.stop && n.stop(); } catch (_) {}
        try { n.disconnect && n.disconnect(); } catch (_) {}
    }
    liveNodes = [];
}

// One phone-tone "burst" (two sines) for `dur` seconds with a smooth envelope (prevents clicks).
function burst(freqs, dur, gainVal = 0.05) {
    const c = audioCtx();
    if (!c) return;
    const t0 = c.currentTime;
    const g = c.createGain();
    g.gain.setValueAtTime(0.0001, t0);
    g.gain.exponentialRampToValueAtTime(gainVal, t0 + 0.04);
    g.gain.setValueAtTime(gainVal, t0 + dur - 0.05);
    g.gain.exponentialRampToValueAtTime(0.0001, t0 + dur);
    g.connect(c.destination);
    liveNodes.push(g);
    for (const f of freqs) {
        const o = c.createOscillator();
        o.type = 'sine';
        o.frequency.value = f;
        o.connect(g);
        o.start(t0);
        o.stop(t0 + dur);
        liveNodes.push(o);
    }
}

function resume() {
    const c = audioCtx();
    if (c && c.state === 'suspended') c.resume().catch(() => {});
}

/** Caller wait tone: 1 s of sound every 4 s (classic 440+480 Hz ringback). */
export function startRingback() {
    stop();
    resume();
    const cycle = () => burst([440, 480], 1.0);
    cycle();
    loopTimer = setInterval(cycle, 4000);
}

/** Incoming call tone: two short rings in a row every 3 s. */
export function startIncoming() {
    stop();
    resume();
    const cycle = () => {
        burst([440, 480], 0.4);
        setTimeout(() => burst([440, 480], 0.4), 600);
    };
    cycle();
    loopTimer = setInterval(cycle, 3000);
}

/** Stop any ringtone currently sounding (idempotent). */
export function stop() {
    if (loopTimer) { clearInterval(loopTimer); loopTimer = null; }
    killNodes();
}
