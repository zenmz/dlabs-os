// Unsent composer text per conversation, kept in localStorage so a switch or reload does not lose it.

export const draftKey = (myId) => `dchatv2.drafts.${myId}`;

export function readDrafts(storage, key) {
    try {
        const parsed = JSON.parse(storage?.getItem(key) || '{}');
        return parsed && typeof parsed === 'object' && !Array.isArray(parsed) ? parsed : {};
    } catch (_) {
        return {};
    }
}

/** Return a new map with the draft for `convId` set, or removed when the text is blank. */
export function withDraft(all, convId, text, mentions = []) {
    const next = { ...all };
    if ((text || '').trim()) next[convId] = { text, mentions };
    else delete next[convId];
    return next;
}
