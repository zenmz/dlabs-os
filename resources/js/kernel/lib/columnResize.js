// Drag-to-resize for a layout column (Sidebar, ListPane); widths persist server-side under `key` via sidebarWidth.js.
import { getSidebarWidth, loadSidebarWidths, resetSidebarWidth, saveSidebarWidth } from './sidebarWidth.js';

export function clampWidth(startWidth, deltaX, min, max) {
    return Math.min(max, Math.max(min, Math.round(startWidth + deltaX)));
}

// `config()` is read on every use so reactive key/min/max props stay current; `setWidth(null)` means "use the stylesheet default".
export function createColumnResize(config, setWidth) {
    let width = null;
    const apply = (next) => {
        width = next;
        setWidth(next);
    };

    return {
        async load() {
            const { key } = config();
            if (!key) return;
            await loadSidebarWidths();
            apply(getSidebarWidth(key));
        },
        onDown(event) {
            const { key, min, max } = config();
            event.preventDefault();
            const startX = event.clientX;
            // Measured width, not `width`: it is null before any drag, and the drag must start from the displayed default.
            const startWidth = event.currentTarget.previousElementSibling?.getBoundingClientRect().width ?? min;

            const onMove = (e) => apply(clampWidth(startWidth, e.clientX - startX, min, max));
            const onUp = () => {
                window.removeEventListener('pointermove', onMove);
                // Persist at the commit point only, not on every pointermove.
                if (key && width !== null) saveSidebarWidth(key, width);
            };

            window.addEventListener('pointermove', onMove);
            window.addEventListener('pointerup', onUp, { once: true });
        },
        onReset() {
            const { key } = config();
            apply(null);
            if (key) resetSidebarWidth(key);
        },
    };
}
