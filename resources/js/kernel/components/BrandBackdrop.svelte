<!--
  BrandBackdrop — latar "aurora" khas DLabsOS yang MENGALIR (bukan polos/putih).
  Empat cahaya: dua warna brand dari mark logo (biru #2088c0 + hijau #58d010)
  plus dua semburat iridescent (cyan + pink) yang mengecho wallpaper default
  desktop. Tiap cahaya morph (translate 2D + scale + denyut opacity) → gerak
  organik seperti gradient cair macOS.

  Base tema dibuat DUA LAPIS (terang & gelap) yang saling crossfade opacity via
  body[data-theme] → pergantian tema HALUS (bukan swap gradien mendadak; gradien
  tak bisa di-transition, opacity bisa). Theme-aware, hormati prefers-reduced-motion.
  Import via @dlabsos/shared/BrandBackdrop.
-->
<div class="brand-backdrop" aria-hidden="true">
    <div class="bb-base bb-base-light"></div>
    <div class="bb-base bb-base-dark"></div>
    <div class="bb-blob bb-blue"></div>
    <div class="bb-blob bb-green"></div>
    <div class="bb-blob bb-cyan"></div>
    <div class="bb-blob bb-pink"></div>
</div>

<style>
    .brand-backdrop {
        position: absolute;
        inset: 0;
        overflow: hidden;
        z-index: 0;
        background: #dfeaf6; /* fallback sebelum lapisan base termuat */
    }

    /* Dua base gradien saling crossfade saat tema berganti (halus). */
    .bb-base {
        position: absolute;
        inset: 0;
        transition: opacity 0.9s ease;
    }

    .bb-base-light {
        background: linear-gradient(155deg, #d3e2fb 0%, #d9ebf3 45%, #d6f0e2 100%);
        opacity: 1;
    }

    .bb-base-dark {
        background: linear-gradient(160deg, #0b1119 0%, #080b10 100%);
        opacity: 0;
    }

    :global(body[data-theme='dark']) .bb-base-light {
        opacity: 0;
    }

    :global(body[data-theme='dark']) .bb-base-dark {
        opacity: 1;
    }

    .bb-blob {
        position: absolute;
        border-radius: 50%;
        filter: blur(80px);
        will-change: transform, opacity;
    }

    .bb-blue {
        width: 48vmax;
        height: 48vmax;
        left: -10vmax;
        top: -12vmax;
        background: radial-gradient(circle, rgb(var(--dlabsos-blue-rgb) / 0.72), transparent 64%);
        opacity: 0.85;
        animation: bb-a 30s ease-in-out infinite alternate;
    }

    .bb-green {
        width: 42vmax;
        height: 42vmax;
        right: -8vmax;
        bottom: -12vmax;
        background: radial-gradient(circle, rgb(var(--dlabsos-green-rgb) / 0.62), transparent 64%);
        opacity: 0.78;
        animation: bb-b 38s ease-in-out infinite alternate;
    }

    .bb-cyan {
        width: 36vmax;
        height: 36vmax;
        right: -4vmax;
        top: -6vmax;
        background: radial-gradient(circle, rgb(120 210 235 / 0.6), transparent 64%);
        opacity: 0.68;
        animation: bb-c 34s ease-in-out infinite alternate;
    }

    .bb-pink {
        width: 34vmax;
        height: 34vmax;
        left: -4vmax;
        bottom: -8vmax;
        background: radial-gradient(circle, rgb(240 170 215 / 0.5), transparent 64%);
        opacity: 0.6;
        animation: bb-d 46s ease-in-out infinite alternate;
    }

    :global(body[data-theme='dark']) .bb-blue { opacity: 0.5; }
    :global(body[data-theme='dark']) .bb-green { opacity: 0.44; }
    :global(body[data-theme='dark']) .bb-cyan { opacity: 0.34; }
    :global(body[data-theme='dark']) .bb-pink { opacity: 0.3; }

    @keyframes bb-a {
        0%   { transform: translate(0, 0) scale(1); }
        50%  { transform: translate(7vmax, 5vmax) scale(1.14); opacity: 0.6; }
        100% { transform: translate(4vmax, 9vmax) scale(1.06); }
    }
    @keyframes bb-b {
        0%   { transform: translate(0, 0) scale(1); }
        50%  { transform: translate(-6vmax, -4vmax) scale(1.12); opacity: 0.55; }
        100% { transform: translate(-9vmax, 2vmax) scale(1.05); }
    }
    @keyframes bb-c {
        0%   { transform: translate(0, 0) scale(1); }
        50%  { transform: translate(-5vmax, 6vmax) scale(1.1); opacity: 0.5; }
        100% { transform: translate(3vmax, 8vmax) scale(1.04); }
    }
    @keyframes bb-d {
        0%   { transform: translate(0, 0) scale(1); }
        50%  { transform: translate(6vmax, -5vmax) scale(1.13); opacity: 0.48; }
        100% { transform: translate(8vmax, -2vmax) scale(1.05); }
    }

    @media (prefers-reduced-motion: reduce) {
        .bb-blob { animation: none; }
    }
</style>
