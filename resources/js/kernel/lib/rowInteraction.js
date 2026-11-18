const CONTROLS = 'button, a, input, select, textarea, label, [role=button], [contenteditable]';

export function fromControl(event, rowEl) {
    const hit = event.target?.closest?.(CONTROLS);
    return !!hit && rowEl.contains(hit) && hit !== rowEl;
}

export function columnStyle(col, width) {
    const parts = [];
    const w = width ?? col.width;
    if (w) parts.push(`width:${typeof w === 'number' ? `${w}px` : w}`);
    if (col.align) parts.push(`text-align:${col.align}`);
    return parts.join(';');
}
