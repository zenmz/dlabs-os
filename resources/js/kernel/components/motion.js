// Shared motion presets (standard easing & durations on GSAP); import via alias @dlabsos/shared/motion.

import { gsap } from 'gsap';

export { gsap };

// Standard durations (seconds).
export const dur = {
    fast: 0.18,
    base: 0.3,
    slow: 0.5,
    intro: 1.1, // "Hello" hero animation
};

// Standard easings (GSAP strings).
export const ease = {
    out: 'power3.out',
    inOut: 'power2.inOut',
    back: 'back.out(1.6)',
};

// Short horizontal shake, used on a wrong PIN.
export function shake(node, { intensity = 8 } = {}) {
    return gsap.fromTo(
        node,
        { x: -intensity },
        { x: 0, duration: dur.slow, ease: 'elastic.out(1, 0.3)', clearProps: 'x' },
    );
}

// Draws an SVG path from empty to full (handwriting effect) via stroke-dasharray/offset; `node` is a <path> or an array of paths.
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
