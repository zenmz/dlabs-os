export function splitHighlight(text, query) {
    const source = String(text ?? '');
    const needle = String(query ?? '').trim();

    if (source === '' || needle === '') return [{ text: source, match: false }];

    const haystack = source.toLowerCase();
    const lower = needle.toLowerCase();
    const parts = [];
    let from = 0;

    for (;;) {
        const at = haystack.indexOf(lower, from);
        if (at === -1) break;

        if (at > from) parts.push({ text: source.slice(from, at), match: false });
        parts.push({ text: source.slice(at, at + needle.length), match: true });
        from = at + needle.length;
    }

    if (from < source.length) parts.push({ text: source.slice(from), match: false });

    return parts.length > 0 ? parts : [{ text: source, match: false }];
}
