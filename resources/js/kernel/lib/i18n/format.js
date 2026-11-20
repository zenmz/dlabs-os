// i18n resolution core, dependency-free (no svelte/store) so `node --test` can run it; pure (key, params, catalogs) -> string.

// `{name}` interpolation: placeholders missing from params stay as-is so typos in templates are visible.
export function interpolate(template, params) {
    if (!params) return template;
    return template.replace(/\{(\w+)\}/g, (match, name) =>
        Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : match,
    );
}

// Minimal plural: `params.count` selects the `_one`/`_other` suffix; not full ICU (no `_zero`/`_few`).
export function pluralKey(key, params) {
    if (!params || typeof params.count !== 'number') return key;
    return params.count === 1 ? `${key}_one` : `${key}_other`;
}

// `catalogs` = { [locale]: { [ns]: { [key]: string } } }. Resolution: ns:key in activeLocale (plural, then plain) -> fallbackLocale -> raw key (dev: wrapped in ⟦⟧).
export function resolveMessage({ key, ns, params, catalogs, activeLocale, fallbackLocale, dev = false }) {
    const candidateKeys = typeof params?.count === 'number' ? [pluralKey(key, params), key] : [key];

    const lookupLocale = (locale) => {
        const bucket = catalogs?.[locale]?.[ns];
        if (!bucket) return undefined;
        for (const candidate of candidateKeys) {
            if (Object.prototype.hasOwnProperty.call(bucket, candidate)) return bucket[candidate];
        }
        return undefined;
    };

    const template = lookupLocale(activeLocale) ?? (activeLocale !== fallbackLocale ? lookupLocale(fallbackLocale) : undefined);

    if (template !== undefined) return interpolate(template, params);

    return dev ? `⟦${ns}:${key}⟧` : key;
}
