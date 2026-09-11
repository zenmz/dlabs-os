// SDK lisensi bersama (ctx.license) — dipakai loader gating kernel (Window.svelte,
// WidgetHost.svelte) & plugin/widget yang ingin cek entitlement fitur-tier sendiri.
// Pola sama `p2p/client.js`: cache module-level + fetch-on-demand, BUKAN Svelte
// store (kecuali kalau nanti butuh reaktivitas UI langsung — belum dibutuhkan).
//
// PENTING: `onChange`/`refresh` di sini BUKAN push realtime — tidak ada
// infrastruktur broadcast Laravel→frontend untuk perubahan entitlement (beda dari
// p2p yang punya SSE daemon lokal). `refresh(productId)` cuma refetch manual +
// notify listener yang sudah subscribe; dipanggil pemanggil eksplisit (mis. widget
// DMarket setelah user "beli" lisensi). Push realtime sungguhan = next-step kalau
// dibutuhkan (lihat docs/10-planning/50-dmarket/50-license/50-runtime-enforcement.md).
//
// `status()` dan `require()` BEDA endpoint, dan bedanya bukan kosmetik:
// `status()` GET (aman dipanggil layar status berkali-kali — ia memang memajukan
// high-water mark jam di server, tapi tak pernah MEMULAI masa coba),
// `require()` POST karena ia boleh MEMULAI masa coba — mengubah keadaan server.
// Keputusan trial sepenuhnya milik backend (App\Licensing\Runtime\LicenseService
// + TrialService); frontend tak pernah menghitung sisa hari sendiri.

import { safeCall } from '../lib/log.js';

const API_BASE = '/api/licenses/decision';

const cache = new Map(); // productId → decision
const inflight = new Map(); // productId → Promise<decision>
const listeners = new Map(); // productId → Set<callback>
// productId yang sudah pernah lewat jalur gerbang. Tanpa ini, `status()` yang
// kebetulan jalan lebih dulu akan menyimpan `absent` ke cache, lalu `require()`
// memakai cache itu dan masa coba tak pernah dimulai — gerbangnya langsung
// tertutup padahal produknya menawarkan trial.
const gated = new Set();

function absentDecision(productId, unavailable = false) {
    return {
        product_id: productId, status: 'absent', allowed: false, license_id: null,
        effective_expiry: null, reason_code: unavailable ? 'server-tak-terjangkau' : null, trial: null,
        // Dipakai internal: keputusan ini BUKAN jawaban server, jadi tak boleh
        // di-cache. Tanpa penanda ini, satu blip jaringan mengunci "absent"
        // untuk sisa sesi walau trialnya sebenarnya hidup di server.
        _unavailable: unavailable,
    };
}

async function fetchDecision(productId, { gate = false } = {}) {
    const url = gate
        ? `${API_BASE}/${encodeURIComponent(productId)}/require`
        : `${API_BASE}/${encodeURIComponent(productId)}`;

    try {
        const r = await fetch(url, {
            method: gate ? 'POST' : 'GET',
            credentials: 'same-origin',
            // Header custom memaksa preflight CORS, jadi situs lain tak bisa
            // memicu POST ini diam-diam lewat form/fetch sederhana.
            headers: { Accept: 'application/json', 'X-Requested-With': 'XMLHttpRequest' },
        });
        if (!r.ok) return absentDecision(productId, true);
        return await r.json();
    } catch (_) {
        // Jaringan/serve mati: fail-closed. Menganggap "tak bisa tanya" sebagai
        // "boleh" akan membuat gerbang ini bisa dilewati hanya dengan memutus
        // koneksi.
        return absentDecision(productId, true);
    }
}

function notify(productId, decision) {
    for (const cb of listeners.get(productId) || []) safeCall('license', cb, decision);
}

// Nomor urut permintaan per produk. Jawaban yang datang dari permintaan LAMA
// tak boleh menimpa cache yang sudah diisi permintaan yang lebih baru: urutan
// selesainya fetch tak dijamin sama dengan urutan dikirimnya, dan sekali
// broadcast `entitlement-changed` memanggil refresh() (jalur GET) berbarengan
// dengan window yang sedang mount (jalur POST), yang menang bisa jadi yang
// salah — cache balik ke `absent` padahal trialnya baru saja dimulai.
const terakhirDikirim = new Map();
let nomorUrut = 0;

function load(productId, { gate = false } = {}) {
    // Permintaan gerbang pertama untuk satu produk menembus cache — sesudah itu
    // hasilnya cukup, karena memulai trial bersifat sekali-jalan (panggilan
    // berikutnya mengembalikan trial yang sama).
    const mustGate = gate && !gated.has(productId);
    // Kunci antrean dipisah supaya permintaan gerbang serempak (mis. lima window
    // tersimpan yang sama-sama menanyakan lisensi core saat boot) tetap
    // di-dedup jadi SATU panggilan, bukan lima POST paralel.
    const key = mustGate ? `gate:${productId}` : productId;

    if (!mustGate && cache.has(productId)) return Promise.resolve(cache.get(productId));
    if (inflight.has(key)) return inflight.get(key);

    const tiket = ++nomorUrut;
    terakhirDikirim.set(productId, tiket);

    const promise = fetchDecision(productId, { gate }).then((decision) => {
        inflight.delete(key);

        if (decision._unavailable) {
            // Jangan simpan apa pun: keputusan ini cuma cerminan server yang tak
            // terjangkau, dan menyimpannya berarti menolak produk ini sampai tab
            // di-reload. Pemanggil tetap menerima penolakan untuk kali ini.
            return decision;
        }

        if (terakhirDikirim.get(productId) === tiket) {
            cache.set(productId, decision);
        }
        if (gate) gated.add(productId);
        return decision;
    });
    inflight.set(key, promise);
    return promise;
}

export const license = {
    /** Status entitlement productId (cache-first). @returns {Promise<object>} LicenseDecision plain object. */
    status: (productId) => load(productId),

    /**
     * Gerbang mount/aksi. Beda dari `status()`: masa coba boleh membuka pintu,
     * dan produk yang menawarkan trial tapi belum pernah dicoba akan MEMULAI
     * trialnya di sini — sekali, di panggilan pertama yang benar-benar butuh.
     */
    require: (productId) => load(productId, { gate: true }),

    /** Invalidasi cache satu productId, fetch ulang, notify listener yang subscribe. */
    async refresh(productId) {
        cache.delete(productId);
        const decision = await load(productId);
        notify(productId, decision);
        return decision;
    },

    /**
     * Langgan perubahan status productId INI. Menyala oleh dua sebab: seseorang
     * memanggil `refresh(productId)`, ATAU server memancarkan
     * `license.entitlement-changed` (lisensi tiba/dicabut lewat mailbox tanpa
     * ada yang menyentuh UI).
     * @returns unsubscribe()
     */
    onChange(productId, cb) {
        if (!listeners.has(productId)) listeners.set(productId, new Set());
        listeners.get(productId).add(cb);
        return () => listeners.get(productId)?.delete(cb);
    },
};

// Push realtime — server memancarkan EntitlementChanged tiap kali keadaan sebuah
// entitlement benar-benar bergerak. Pola & toleransi Echo-absen menyalin
// windowStore.js: `npm run dev` tanpa `reverb:start` harus tetap jalan, cuma
// tanpa push (refresh manual masih bekerja).
//
// Cache di-invalidasi lalu di-fetch ulang, BUKAN ditimpa payload broadcast —
// payload itu cuma pemberitahuan "ada yang berubah", sedangkan keputusan
// (`allowed`, trial, expiry) tetap milik server lewat endpoint decision.
if (typeof window !== 'undefined' && typeof window.Echo !== 'undefined') {
    window.Echo.channel('licenses').listen('.license.entitlement-changed', (data) => {
        const productId = data?.product_id;
        if (!productId) return;
        // Hanya produk yang benar-benar ada yang melanggan/pernah ditanyakan —
        // tak perlu memanggil server untuk produk yang tak dipedulikan tab ini.
        if (!cache.has(productId) && !listeners.has(productId)) return;
        license.refresh(productId);
    });
}

export default license;
