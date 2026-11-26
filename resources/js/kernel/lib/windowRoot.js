// A window's leading element touches its top-left corner (every ancestor up to the window body is a first child), so it shares the zone with the traffic lights.
export function findLeadingWindow(node) {
    const win = node?.closest?.('.dlabsos-window');
    const main = win?.querySelector(':scope > .dlabsos-window-main');
    if (!main) return null;
    let current = node;
    for (let depth = 0; depth < 6; depth++) {
        const parent = current.parentElement;
        if (!parent || parent.firstElementChild !== current) return null;
        if (parent === main) return win;
        current = parent;
    }
    return null;
}

// Drops a window flag unless another leading element still claims it; leadership is checked at mount only, so a sibling inserted above later is not detected.
export function releaseWindowFlag(win, flag, ownerSelector, self) {
    if (!win) return;
    const others = [...win.querySelectorAll(ownerSelector)].filter((node) => node !== self && node.closest('.dlabsos-window') === win);
    if (others.length === 0) win.classList.remove(flag);
}
