export const EASE_OUT = 'cubic-bezier(0.32, 0.72, 0, 1)';
export const EASE_SPRING = 'cubic-bezier(0.34, 1.3, 0.64, 1)';
export const EASE_IN = 'cubic-bezier(0.4, 0, 1, 1)';

export function reducedMotion() {
    return typeof window !== 'undefined' && window.matchMedia?.('(prefers-reduced-motion: reduce)').matches;
}

// Svelte transitions: grow from / shrink toward `origin` (a CSS transform-origin), transform + opacity only.
export function windowOpen(node, { origin = 'center' } = {}) {
    node.style.transformOrigin = origin;
    return {
        duration: reducedMotion() ? 0 : 280,
        css: (t) => `transform: scale(${0.88 + 0.12 * t}); opacity: ${Math.min(1, t * 1.6)}`,
        easing: springOut,
    };
}

export function windowClose() {
    return {
        duration: reducedMotion() ? 0 : 180,
        css: (t) => `transform: scale(${0.92 + 0.08 * t}); opacity: ${t}`,
        easing: (t) => t * t,
    };
}

// Approximates EASE_SPRING (slight overshoot) for Svelte's JS easing slot.
function springOut(t) {
    const s = 1.3;
    const u = t - 1;
    return u * u * ((s + 1) * u + s) + 1;
}

export function center(rect) {
    return { x: rect.left + rect.width / 2, y: rect.top + rect.height / 2 };
}

// FLIP: animate `el` from rect `from` to its current layout using transform only.
export function flipFrom(el, from) {
    if (!el || !from || reducedMotion()) return null;
    const to = el.getBoundingClientRect();
    if (!to.width || !to.height) return null;
    const sx = from.width / to.width;
    const sy = from.height / to.height;
    const dx = from.left - to.left;
    const dy = from.top - to.top;
    if (Math.abs(dx) < 1 && Math.abs(dy) < 1 && Math.abs(sx - 1) < 0.01 && Math.abs(sy - 1) < 0.01) return null;
    el.style.willChange = 'transform';
    const anim = el.animate(
        [{ transformOrigin: '0 0', transform: `translate(${dx}px, ${dy}px) scale(${sx}, ${sy})` }, { transformOrigin: '0 0', transform: 'none' }],
        { duration: 350, easing: EASE_OUT },
    );
    anim.finished.catch(() => {}).finally(() => { el.style.willChange = ''; });
    return anim;
}

// Minimize/restore toward a target rect (dock icon); reverse plays it back out.
export function toTarget(el, target, { reverse = false } = {}) {
    if (!el || reducedMotion()) return null;
    const w = el.getBoundingClientRect();
    const a = center(w);
    const b = target ? center(target) : { x: a.x, y: window.innerHeight };
    const shrunk = { transform: `translate(${b.x - a.x}px, ${b.y - a.y}px) scale(0.1)`, opacity: 0 };
    const full = { transform: 'none', opacity: 1 };
    el.style.willChange = 'transform, opacity';
    const anim = el.animate(reverse ? [shrunk, full] : [full, shrunk], {
        duration: reverse ? 380 : 340,
        easing: EASE_OUT,
        fill: 'forwards',
    });
    anim.finished.catch(() => {}).finally(() => { el.style.willChange = ''; });
    return anim;
}
