// Chrome window milik core: FOOTER (status bar) + INSPECTOR (panel kanan).
// Plugin TIDAK lagi menggambar status bar / panel detail sendiri — cukup panggil
// `ctx.window.setStatus(...)` dan `ctx.window.inspector.open(...)` (di-wire di
// Window.svelte lewat chromeFor()). WindowChrome.svelte yang benar-benar merender
// keduanya sebagai flex-child, jadi body window MENYUSUT — beda dari `.dlabsos-statusbar`
// lama yang `position:absolute` dan menutupi baris terakhir konten.
//
// Pola imperatif & persisten (plugin yang kontrol kapan tampil/hilang), sama seperti
// pipStore.js — bukan one-shot berbasis Promise seperti dialogStore.js.
//
// Pembagian state:
// - DI SINI (transient, hilang saat window ditutup): isi status, buka/tutup inspector,
//   judulnya, dan elemen kontainer tempat plugin me-mount komponennya.
// - DI windowStore.js (persisten, ikut `Setting window_layout`): lebar inspector &
//   status terlipat — geometri window, bukan isi.
import { get, writable } from 'svelte/store';
import { setInspectorChrome, onWindowArgs, clearWindowArgListeners, closeWindow, setWindowArgs, setWindowTitle } from './windowStore.js';

// [{ windowId, status, inspector }]
//   status    = null | { state, left: item[], right: item[] }
//   inspector = null | { title, el, onClose }
export const windowChromes = writable([]);

/** Baca entri chrome satu window (null kalau plugin belum pernah memakainya). */
function entry(windowId) {
    return get(windowChromes).find((c) => c.windowId === windowId) ?? null;
}

/**
 * `create: false` untuk operasi yang MENGHAPUS (clearStatus / inspector.close):
 * tanpa ini, plugin yang membersihkan diri di jalur teardown-nya akan MENGHIDUPKAN
 * KEMBALI entri window yang barusan dibuang `clearChromeForWindow`, dan entri hantu
 * itu menumpuk sepanjang sesi (satu per window yang pernah dibuka-tutup).
 */
function patch(windowId, changes, { create = true } = {}) {
    windowChromes.update((list) => {
        const found = list.find((c) => c.windowId === windowId);
        if (!found) return create ? [...list, { windowId, status: null, inspector: null, ...changes }] : list;
        return list.map((c) => (c.windowId === windowId ? { ...c, ...changes } : c));
    });
}

// Item status boleh ditulis ringkas sebagai string — dinormalkan di satu tempat
// supaya WindowChrome cuma menghadapi satu bentuk.
function normalizeItems(items) {
    if (!items) return [];
    return (Array.isArray(items) ? items : [items])
        .map((it) => (typeof it === 'string' ? { text: it } : it))
        // Idiom penjaga yang dipakai plugin adalah `angka && {…}` / `teks && {…}`,
        // yang menghasilkan 0 dan '' — BUKAN false. Menyaring falsy saja tak cukup:
        // item tanpa teks/ikon/spinner tetap merender <span> kosong yang memakan
        // `gap` footer, tampak seperti spasi menggantung.
        .filter((it) => it && (it.text || it.icon || it.spinner));
}

/** Dibuat oleh Window.svelte per window (`chromeFor(win.id)`), diekspos ke plugin
 *  lewat `ctx.window`. */
export function chromeFor(windowId) {
    return {
        /**
         * Isi footer window. Panggil ulang tiap kali isinya berubah (mis. dari blok
         * reaktif) — panggilan ini mengganti seluruh isi, bukan menambah.
         *
         *   setStatus({
         *     state: 'idle' | 'running' | 'done' | 'failed',
         *     left:  ['12 online', { text: '11 belum dikenal', tone: 'warn' }],
         *     right: [{ text: 'Pindai 5 jam lalu', tone: 'dim' }],
         *   })
         *
         * Item: `{ text, tone?, icon?, title?, onClick?, spinner? }`. `icon` dirujuk
         * DENGAN NAMA lewat registry kernel `components/icons.js` (bukan komponen),
         * karena kontrak ini data polos supaya bisa dipanggil dari JS mana pun.
         * Item ber-`onClick` dirender sebagai tombol.
         */
        setStatus(status) {
            if (!status) return this.clearStatus();
            patch(windowId, {
                status: {
                    state: status.state ?? 'idle',
                    left: normalizeItems(status.left),
                    right: normalizeItems(status.right),
                },
            });
        },

        /** Footer hilang sama sekali (bukan jadi bar kosong) — body window kembali penuh. */
        clearStatus() {
            patch(windowId, { status: null }, { create: false });
        },

        inspector: {
            /**
             * Buka panel kanan dan kembalikan elemen DOM untuk diisi plugin:
             *
             *   const el = ctx.window.inspector.open({ title: '192.168.100.12' });
             *   instance = mount(HostDetail, { target: el, props: { host } });
             *
             * Elemen dibuat DI SINI (detached) lalu disisipkan WindowChrome ke dalam
             * bingkainya — supaya open() bisa mengembalikan elemen SEKARANG JUGA, tanpa
             * plugin perlu menunggu Svelte selesai merender panelnya.
             *
             * Idempotent: dipanggil ulang saat panel sudah terbuka mengembalikan
             * kontainer yang SUDAH DIKOSONGKAN, jadi plugin bisa langsung mount ulang
             * untuk item terpilih yang lain. Plugin tetap wajib `unmount()` instance
             * lamanya sendiri SEBELUM memanggil open() lagi — kernel tidak tahu
             * komponen apa yang ada di dalam sana.
             */
            open({ title = '', width } = {}) {
                const current = entry(windowId)?.inspector ?? null;
                const el = current?.el ?? document.createElement('div');
                el.replaceChildren();
                if (!current) {
                    // Panel BARU dibuka. "Terlipat" adalah keputusan user tentang panel
                    // yang sedang itu, bukan preferensi abadi — kalau dibiarkan lengket,
                    // memilih item berikutnya cuma memunculkan lidah tipis dan terasa
                    // seperti klik yang tidak terjadi apa-apa.
                    setInspectorChrome(windowId, { collapsed: false });
                    // `width` = lebar awal usulan plugin; hanya dipakai kalau window ini
                    // belum punya lebar tersimpan (user yang pernah menyeret selalu menang).
                    if (width) setInspectorChrome(windowId, { width }, { onlyIfUnset: true });
                }
                patch(windowId, { inspector: { title, el, onClose: current?.onClose ?? null } });
                return el;
            },

            /** Ganti judul di header panel tanpa membongkar isinya (mis. pindah pilihan). */
            setTitle(title) {
                const current = entry(windowId)?.inspector;
                if (current) patch(windowId, { inspector: { ...current, title } });
            },

            /** Tutup panel. Kontainer dibuang bersama entri — plugin harus sudah
             *  meng-unmount komponennya. TIDAK memicu onClose (lihat di bawah). */
            close() {
                patch(windowId, { inspector: null }, { create: false });
            },

            /**
             * Dipanggil saat USER menutup panel lewat tombol X di header (chrome kernel),
             * supaya plugin bisa membersihkan state pilihannya. SENGAJA tidak ikut
             * terpicu oleh `close()` programatik — kalau ikut, plugin yang memanggil
             * close() dari dalam handler-nya sendiri gampang membuat lingkaran.
             */
            onClose(fn) {
                const current = entry(windowId)?.inspector;
                if (current) patch(windowId, { inspector: { ...current, onClose: fn } });
            },

            get isOpen() {
                return !!entry(windowId)?.inspector;
            },
        },

        /**
         * Args baru saat app lain memanggil `openWindow` untuk window ini yang SUDAH
         * terbuka. Args saat window lahir tetap dibaca dari `ctx.args`; callback ini
         * tak dipanggil untuknya. Mengembalikan pelepas; listener juga dibuang saat
         * window dibongkar.
         */
        onArgs(callback) {
            return onWindowArgs(windowId, callback);
        },

        /** Ganti args tersimpan window ini (ikut persist) tanpa fokus dan tanpa `onArgs`; untuk membuang permintaan sekali pakai sesudah ditangani. */
        setArgs(args) {
            return setWindowArgs(windowId, args);
        },

        /** Ganti judul window ini (titlebar & taskbar, ikut persist), mis. saat dokumen yang dibuka di-rename. */
        setTitle(title) {
            return setWindowTitle(windowId, title);
        },

        /** Tutup window ini sendiri, sama seperti tombol tutup; untuk window sekali pakai yang args-nya tak boleh hidup lagi sesudah muat ulang. */
        close() {
            closeWindow(windowId);
        },
    };
}

/** Dipanggil WindowChrome saat user menekan tombol X di header inspector. */
export function closeInspectorByUser(windowId) {
    const current = entry(windowId)?.inspector;
    patch(windowId, { inspector: null });
    current?.onClose?.();
}

/** Dipanggil Window.svelte di onDestroy — window ditutup → chrome miliknya ikut hilang. */
export function clearChromeForWindow(windowId) {
    windowChromes.update((list) => list.filter((c) => c.windowId !== windowId));
    clearWindowArgListeners(windowId);
}
