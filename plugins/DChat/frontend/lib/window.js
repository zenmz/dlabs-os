// History window: how many LAST messages may enter the DOM. Rendering a long history whole puts thousands of bubbles in the DOM and scrollHeight balloons; layout/paint gets heavy (the list is expensive, not the data). Full history STAYS in memory; only what is rendered is limited.
// Pure functions without runes, testable with `node --test` (lib/__tests__/window.test.js).

/** Initial window size, and the size of each step when the user scrolls up. */
export const WINDOW_STEP = 60;

/**
 * Take the LAST `shown` messages of `list`.
 *
 * A nonsensical `shown` (0, negative, NaN, undefined) FALLS BACK to `WINDOW_STEP`, **not** to "show everything": a caller that forgets or resets `shown` would otherwise bring back the exact defect this exists to prevent, with no error, just a heavy tab again.
 *
 * @param {Array<object>} list messages ordered old→new
 * @param {number} shown how many may be rendered
 * @returns {{ list: Array<object>, hiddenCount: number, hasOlder: boolean }}
 */
export function windowMessages(list, shown) {
    const src = Array.isArray(list) ? list : [];
    const n = Number.isFinite(shown) && shown > 0 ? Math.floor(shown) : WINDOW_STEP;
    if (n >= src.length) return { list: src, hiddenCount: 0, hasOlder: false };
    return { list: src.slice(src.length - n), hiddenCount: src.length - n, hasOlder: true };
}
