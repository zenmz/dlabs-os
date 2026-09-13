// Ringtone call via WebAudio — TANPA aset biner (disintesis oscillator). Dua pola:
//   ringback  → sisi PEMANGGIL selagi menunggu dijawab (`phase==='ringing'`)
//   incoming  → sisi PENERIMA saat panggilan masuk (`phase==='incoming'`)
// Best-effort: kalau AudioContext diblokir autoplay policy, degrade SENYAP. Singleton
// level-modul: satu ringtone aktif dalam satu waktu (start memanggil stop dulu).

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

// Satu "burst" nada telepon (dua sinus) selama `dur` detik dgn envelope halus (cegah klik).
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

/** Nada tunggu pemanggil: 1 dtk bunyi tiap 4 dtk (pola ringback klasik 440+480 Hz). */
export function startRingback() {
    stop();
    resume();
    const cycle = () => burst([440, 480], 1.0);
    cycle();
    loopTimer = setInterval(cycle, 4000);
}

/** Nada panggilan masuk: dua dering pendek beruntun tiap 3 dtk. */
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

/** Hentikan ringtone apa pun yang sedang berbunyi (idempoten). */
export function stop() {
    if (loopTimer) { clearInterval(loopTimer); loopTimer = null; }
    killNodes();
}
