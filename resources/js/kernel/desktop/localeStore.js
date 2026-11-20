// Persists the language preference in the backend (Setting `locale`), alongside themeStore.js. The source of
// truth for `locale` stays lib/i18n/index.js (needed there before the first frame); this file only bridges it to the server.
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
    .catch(swallow('localeStore', 'failed to load language preference — using localStorage cache'));

export function setLocale(value) {
    setRuntimeLocale(value);
    fetch(API_URL, {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
        body: JSON.stringify({ locale: value }),
    }).catch(swallow('localeStore', 'failed to save language — still applied this session'));
}
