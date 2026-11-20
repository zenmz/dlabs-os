// Single source of truth for form/dialog key semantics (dialogs, chat composers, commit-on-blur fields).
// Native behavior stays native (implicit form submission); only IME detection, Cmd/Ctrl+Enter and target sorting live here.

/** True for any Enter/Return key (including numpad Enter). */
function isEnterKey(event) {
    return event.key === 'Enter';
}

/** True while an IME is composing; keyCode 229 covers IMEs that send it before `isComposing` is true. */
export function isComposing(event) {
    return event.isComposing === true || event.keyCode === 229;
}

/** Plain Enter meaning submit: no Shift/Cmd/Ctrl/Alt and no IME composition. */
export function isEnterSubmit(event) {
    return (
        isEnterKey(event) &&
        !event.shiftKey &&
        !event.metaKey &&
        !event.ctrlKey &&
        !event.altKey &&
        !isComposing(event)
    );
}

/** Cmd+Enter (macOS) or Ctrl+Enter (Windows/Linux); the submit path inside a textarea. */
export function isCommandEnter(event) {
    return (
        isEnterKey(event) &&
        (event.metaKey || event.ctrlKey) &&
        // As strict as isEnterSubmit: Cmd+Shift/Alt+Enter are usually other shortcuts
        !event.shiftKey &&
        !event.altKey &&
        !isComposing(event)
    );
}

/** Whether the event comes from an element accepting free text. */
export function isEditableTarget(event) {
    const el = event.target;
    return (
        el instanceof Element &&
        el.closest('input, textarea, select, [contenteditable=""], [contenteditable="true"]') != null
    );
}

/** Whether the target swallows Enter as a character (textarea / contenteditable). */
export function isMultilineTarget(event) {
    const el = event.target;
    if (!(el instanceof Element)) return false;
    return el.closest('textarea, [contenteditable=""], [contenteditable="true"]') != null;
}

/**
 * Chat composer keydown: Enter sends, Shift+Enter newline, Cmd/Ctrl+Enter sends, IME-safe.
 * `before` runs first and may return `true` to claim the event (overlay menus).
 *
 *     <textarea on:keydown={composerKeydown({ send, before: menuKeydown })} />
 */
export function composerKeydown({ send, before = null }) {
    return (event) => {
        if (before && before(event) === true) return;
        if (!isEnterSubmit(event) && !isCommandEnter(event)) return;
        event.preventDefault();
        send(event);
    };
}

/** Commit-on-blur field: Enter blurs instead of submitting the surrounding form. */
export function commitOnEnter(event) {
    if (!isEnterSubmit(event)) return false;
    event.preventDefault();
    event.target?.blur?.();
    return true;
}
