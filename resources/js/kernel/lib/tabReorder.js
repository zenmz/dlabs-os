/** Insert index of the dragged item among the others; `mids` = X-axis midpoints of the other items, in order. */
export function insertIndex(mids, pointerX) {
    for (let i = 0; i < mids.length; i++) {
        if (pointerX < mids[i]) return i;
    }
    return mids.length;
}

/** Copy of `list` with the element at `from` moved to `to`. */
export function moveItem(list, from, to) {
    if (from === to || from < 0 || from >= list.length) return list.slice();
    const next = list.slice();
    const [item] = next.splice(from, 1);
    next.splice(Math.max(0, Math.min(to, next.length)), 0, item);
    return next;
}

/** True once the pointer moved past the threshold before a drag counts as started. */
export function passedThreshold(startX, currentX, threshold = 6) {
    return Math.abs(currentX - startX) >= threshold;
}
