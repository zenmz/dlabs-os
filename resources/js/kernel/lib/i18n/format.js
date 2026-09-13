// Inti resolusi i18n — bebas dependensi (tidak import svelte/store) supaya bisa
// diuji langsung dengan `node --test` tanpa environment Svelte. index.js/catalogs.js
// yang menjembatani ke store; modul ini murni fungsi (key, params, katalog) → string.

// Interpolasi `{name}` — placeholder yang tak ada di params dibiarkan apa adanya
// (bukan dihapus) supaya template yang salah ketik kelihatan, bukan senyap hilang.
export function interpolate(template, params) {
    if (!params) return template;
    return template.replace(/\{(\w+)\}/g, (match, name) =>
        Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : match,
    );
}

// Plural minimal: `params.count` menentukan suffix `_one`/`_other`. Bukan ICU
// penuh (tak ada `_zero`/`_few`/dst) — cukup untuk EN, diperluas kalau locale
// lain butuh lebih dari dua bentuk.
export function pluralKey(key, params) {
    if (!params || typeof params.count !== 'number') return key;
    return params.count === 1 ? `${key}_one` : `${key}_other`;
}

// `catalogs` berbentuk { [locale]: { [ns]: { [key]: string } } }. Resolusi:
// ns:key pada activeLocale (plural dulu, lalu bentuk polos) → ns:key pada
// fallbackLocale (plural dulu, lalu polos) → key mentah (dev: dibungkus ⟦⟧).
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
