// Preset motion bersama DLabsOS — easing & durasi standar di atas GSAP, supaya
// animasi lock screen, wizard, dan komponen mendatang konsisten (bukan angka
// easing/durasi tersebar ad-hoc). Import lewat alias @dlabsos/shared/motion.
//
//   import { gsap, dur, ease, shake, drawStroke } from '@dlabsos/shared/motion';
//
// Kontrak: aditif & backward-compatible seperti design system lain.

import { gsap } from 'gsap';

export { gsap };

// Durasi standar (detik) — selaras nuansa macOS: cepat & halus, bukan lamban.
export const dur = {
    fast: 0.18,
    base: 0.3,
    slow: 0.5,
    intro: 1.1, // animasi hero "Hello"
};

// Easing standar (string GSAP).
export const ease = {
    out: 'power3.out',
    inOut: 'power2.inOut',
    back: 'back.out(1.6)',
};

// Getar horizontal singkat — dipakai saat PIN salah (lock screen / wizard).
export function shake(node, { intensity = 8 } = {}) {
    return gsap.fromTo(
        node,
        { x: -intensity },
        { x: 0, duration: dur.slow, ease: 'elastic.out(1, 0.3)', clearProps: 'x' },
    );
}

// Gambar path SVG dari kosong → penuh (efek tulisan tangan). `node` = elemen
// <path> (atau array path) yang stroke-nya mau digambar. Mengandalkan
// stroke-dasharray/offset = panjang path, jadi tak butuh plugin DrawSVG.
export function drawStroke(node, { duration = dur.intro, delay = 0, ease: e = ease.inOut } = {}) {
    const paths = Array.isArray(node) ? node : [node];
    const tl = gsap.timeline();
    paths.forEach((path, i) => {
        const len = path.getTotalLength();
        gsap.set(path, { strokeDasharray: len, strokeDashoffset: len });
        tl.to(path, { strokeDashoffset: 0, duration, ease: e }, delay + i * (duration * 0.15));
    });
    return tl;
}
