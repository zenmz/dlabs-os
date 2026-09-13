// Persist preferensi bahasa di backend (Setting `locale`), sejajar themeStore.js —
// tapi TIDAK bikin writable baru: `locale` sumber kebenarannya tetap
// lib/i18n/index.js (dibutuhkan di sana lebih dulu untuk resolusi t()/scopedT()
// sebelum frame pertama, sebelum modul ini sempat fetch backend). File ini murni
// menjembatani store itu ke Setting server-side, mengikuti pola fetch/PUT
// module-scope + swallow() yang sama dengan themeStore.js.
import { locale, setLocale as setRuntimeLocale } from '../lib/i18n/index.js';
import { swallow } from '../lib/log.js';

const API_URL = '/api/desktop-preferences/locale';

export { locale };

fetch(API_URL)
    .then((r) => r.json())
    .then((data) => {
        if (typeof data.locale === 'string' && data.locale) {
            setRuntimeLocale(data.locale);
        }
    })
    .catch(swallow('localeStore', 'gagal memuat preferensi bahasa — pakai cache localStorage'));

export function setLocale(value) {
    setRuntimeLocale(value);
    fetch(API_URL, {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
        body: JSON.stringify({ locale: value }),
    }).catch(swallow('localeStore', 'gagal menyimpan bahasa — tetap kepakai di sesi ini'));
}
