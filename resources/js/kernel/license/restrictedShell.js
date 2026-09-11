// Restricted shell — keadaan desktop saat lisensi CORE tidak aktif.
//
// Aturan pokoknya dari docs/10-planning/50-dmarket/50-license/50-runtime-enforcement.md
// §"Lisensi core dan bootstrap": core TAK BOLEH mengunci user keluar total,
// justru DMarket/DSystem/P2P-lah alat yang dipakai untuk memulihkan keadaan.
// Mengunci semuanya akan membuat satu-satunya jalan keluar adalah mengedit
// database dari terminal — itu bukan produk, itu jebakan.
//
// Gerbang core SENGAJA belum dinyalakan (`core_gate` default false di
// config/licensing.php). Modul ini ada supaya saat dinyalakan nanti, daftar
// permukaan pemulihannya sudah ditulis dan diuji, bukan didadak.
//
// Daftar permukaan pemulihan bersumber dari server: `config/licensing.php` →
// `recovery_surfaces`, dikirim lewat `/api/licenses/status` bersama `core_gate`.
// Alasannya bukan kerapian: server perlu daftar yang SAMA untuk menghitung
// dampak pengarmiran (`GateReadiness`, kartu "Kesiapan gerbang core" di License
// Center), dan dua salinan daftar yang sama pasti menyimpang cepat atau lambat.

/** Produk yang mewakili lisensi OS itu sendiri. */
export const CORE_PRODUCT_ID = 'dlabsos-core';

let gatePromise = null;

/**
 * Jawaban server soal gerbang: `{ armed, recoverySurfaces }`.
 *
 * Kalau pertanyaannya tak terjawab (server mati, respons rusak), kita pilih
 * TIDAK menggerbang. Gerbang yang menyala karena jaringan bermasalah akan
 * mengunci user justru di saat ia paling butuh masuk — dan sekarang alasannya
 * bertambah satu: tanpa daftar permukaan pemulihan, gerbang yang menyala akan
 * menutup JUGA jalan keluarnya.
 */
function loadGate() {
    if (gatePromise) return gatePromise;

    gatePromise = fetch('/api/licenses/status', { credentials: 'same-origin' })
        .then((r) => (r.ok ? r.json() : null))
        .then((data) => ({
            armed: data?.core_gate === true && Array.isArray(data?.recovery_surfaces),
            recoverySurfaces: new Set(Array.isArray(data?.recovery_surfaces) ? data.recovery_surfaces : []),
        }))
        .catch(() => {
            // Jangan simpan KEGAGALAN: satu blip saat boot akan mematikan gerbang
            // core sampai tab di-reload. Fail-open-nya disengaja (lihat docblock),
            // tapi hanya untuk permintaan ini — yang berikutnya bertanya lagi.
            gatePromise = null;
            return { armed: false, recoverySurfaces: new Set() };
        });

    return gatePromise;
}

/**
 * Permukaan yang tetap terbuka walau core tak berlisensi. Bukan daftar
 * "yang gratis" — ini daftar "yang dibutuhkan untuk keluar dari keadaan ini":
 * membeli/mengaktifkan lisensi, menyalakan sinkronisasi mesh, mengimpor bundle,
 * mencadangkan data, dan mendiagnosa kenapa gerbangnya menutup.
 *
 * Slug plugin DAN slug widget dibaca dari set yang sama — dua-duanya lewat
 * gerbang ini (`Window.svelte` untuk window, `WidgetHost.svelte` untuk kartu
 * rail & panel overlay).
 */
export async function isRecoverySurface(slug) {
    const { recoverySurfaces } = await loadGate();

    return recoverySurfaces.has(slug);
}

/**
 * Apakah gerbang core aktif di instalasi ini. Jawabannya milik SERVER —
 * konstanta frontend bisa diubah siapa pun lewat devtools.
 */
export async function isCoreGateArmed() {
    const { armed } = await loadGate();

    return armed;
}

/**
 * Slug surface desktop (kartu rail & panel overlay) yang harus DISEMBUNYIKAN
 * karena gerbang core menutup — bukan diganti LicenseGate satu per satu.
 *
 * Bedanya bermakna. `metrics` saja punya 3 kartu rail, dan ai-chat/greeting
 * masing-masing panel mengambang: memasang gerbang per-surface mengubah desktop
 * jadi deretan papan peringatan yang tak bisa ditutup, di layar orang yang
 * justru sedang berusaha memulihkan lisensinya. Window tetap menampilkan
 * LicenseGate (lihat `Window.svelte`) karena user MEMBUKANYA sendiri — di situ
 * penjelasan "kenapa tak bisa dibuka" memang yang dicari.
 *
 * `isCoreAllowed` disuntikkan pemanggil (bukan di-import) supaya modul ini tak
 * bergantung pada klien lisensi — sekaligus membuatnya bisa diuji tanpa DOM.
 *
 * @param {string[]} slugs
 * @param {() => Promise<boolean>} isCoreAllowed
 * @returns {Promise<Set<string>>}
 */
export async function surfacesBlockedByCoreGate(slugs, isCoreAllowed) {
    if (!(await isCoreGateArmed())) return new Set();
    if (await isCoreAllowed()) return new Set();

    const { recoverySurfaces } = await loadGate();

    return new Set(slugs.filter((slug) => !recoverySurfaces.has(slug)));
}

/** Hanya untuk test — buang jawaban yang sudah di-cache. */
export function resetCoreGateCache() {
    gatePromise = null;
}
