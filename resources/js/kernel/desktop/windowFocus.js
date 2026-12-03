// Pure focus rules shared by the reactive `windowFocused` store and the dock toggle; kept free of stores so node tests can import it.

// Topmost visible window: a fullscreen window only while its own space is active, a normal one only on the desktop space.
export function isWindowFocused(list, activeSpaceId, id) {
    const me = list.find((w) => w.id === id);
    if (!me || me.minimized) return false;
    if (me.mode === 'fullscreen') return activeSpaceId === id;
    if (activeSpaceId !== null) return false;
    const top = Math.max(0, ...list.filter((w) => !w.minimized && w.mode !== 'fullscreen').map((w) => w.zIndex));
    return me.zIndex === top;
}

export function isAppFocused(list, activeSpaceId, pluginSlug) {
    return list.some((w) => w.pluginSlug === pluginSlug && isWindowFocused(list, activeSpaceId, w.id));
}

// Dock indicator: 'active' (focused), 'background' (visible, not focused), 'minimized' (all hidden), null (not running).
export function appDockState(list, activeSpaceId, pluginSlug) {
    const mine = list.filter((w) => w.pluginSlug === pluginSlug);
    if (mine.length === 0) return null;
    if (isAppFocused(list, activeSpaceId, pluginSlug)) return 'active';
    return mine.every((w) => w.minimized) ? 'minimized' : 'background';
}
