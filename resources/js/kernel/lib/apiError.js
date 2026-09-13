// Menerjemahkan respons error backend berkontrak { message, key?, params? }
// (lihat app/Support/ApiMessage.php) — `key` berbentuk 'ns::path.to.key' untuk
// paket, atau 'path.to.key' polos (ns default 'kernel') untuk pesan core.
import { tSync } from './i18n/index.js';

export function translateApiError(response) {
    if (!response || typeof response !== 'object') return tSync('apiError.generic');

    if (typeof response.key === 'string' && response.key) {
        const [ns, rawKey] = response.key.includes('::') ? response.key.split('::', 2) : ['kernel', response.key];
        return tSync(rawKey, response.params, ns);
    }

    return response.message || tSync('apiError.generic');
}
