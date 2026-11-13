import { derived, get, writable } from 'svelte/store';
import { swallow, warn } from '../lib/log.js';
import { cloneWindowArgs, createWindowArgsChannel, restoredWindowArgs } from '../lib/windowArgs.js';
// Inisialisasi window.Echo (broadcaster Reverb) — modul ini side-effect-only,
// dipakai di bawah untuk sinkronisasi realtime antar tab/desktop.
import '../../echo.js';

const STORAGE_KEY = 'workspace.windows.v1';
const STORAGE_SPACE_KEY = 'workspace.activeSpace.v1';
const API_URL = '/api/window-layout';
const MIN_WIDTH = 260;
const MIN_HEIGHT = 180;
// Jarak clamp dari tepi layar. 0 = window boleh ditarik/dipindah mepet tepi
// (drag & resize manual bisa menyentuh tepi, sesuai keinginan "maksimal"). Kalau
// mau selalu ada jarak dari tepi, naikkan nilai ini.
const VIEWPORT_MARGIN = 0;
// Jarak window "zoom" (double-click titlebar) dari tepi. Dempet: hanya sisakan
// gap kecil dari dock di kiri; sisi atas/kanan/bawah mepet tepi layar.
const ZOOM_GAP = 8;

// `crypto.randomUUID()` cuma tersedia di secure context (https / http://localhost).
// App ini diakses via http://server.test:5758 (hostname custom, BUKAN "localhost") —
// origin dianggap insecure oleh browser, jadi `randomUUID` hilang meski `crypto`
// sendiri ada. `crypto.getRandomValues()` tetap tersedia di context insecure, jadi
// dipakai sebagai fallback manual RFC4122 v4.
function randomId() {
    if (typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function') {
        return crypto.randomUUID();
    }
    const bytes = new Uint8Array(16);
    crypto.getRandomValues(bytes);
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    const hex = [...bytes].map((b) => b.toString(16).padStart(2, '0')).join('');
    return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20)}`;
}

function viewportSize() {
    if (typeof window === 'undefined') return { w: 1280, h: 800 };
    return { w: window.innerWidth, h: window.innerHeight };
}

// Clamp POSISI saja (ukuran tetap) supaya window utuh di dalam viewport — dipakai
// saat drag. Kalau window kebetulan lebih besar dari viewport, minimal pojok
// kiri-atas (titlebar) tetap kelihatan (batas atas dari Math.max).
function clampPosition(win) {
    const { w: vw, h: vh } = viewportSize();
    const x = Math.min(Math.max(win.x, VIEWPORT_MARGIN), Math.max(VIEWPORT_MARGIN, vw - win.width - VIEWPORT_MARGIN));
    const y = Math.min(Math.max(win.y, VIEWPORT_MARGIN), Math.max(VIEWPORT_MARGIN, vh - win.height - VIEWPORT_MARGIN));
    return { ...win, x, y };
}

// Sesuaikan UKURAN + posisi supaya muat & tampil penuh di viewport. Dipakai saat
// membuka window, memuat layout tersimpan, dan saat jendela browser di-resize —
// jadi window sebesar 1100px tak pernah "nyembul" di layar sempit (mis. 822px).
//
// reqWidth/reqHeight = ukuran yang DIMINTA user (boleh > viewport); width/height =
// versi ter-render yang di-clamp. Menyimpan req bikin clamp-viewport TIDAK lossy:
// saat browser dilebarkan lagi, window pulih ke ukuran semula (bukan kekunci di
// ukuran menyusut). Window lama tanpa req → req diambil dari ukuran saat ini.
function fitToViewport(win) {
    // Window yang sedang zoom/full-screen selalu mengisi ulang mengikuti viewport
    // (bukan sekadar di-clamp) — jadi tetap pas saat browser diperbesar/diperkecil.
    if (win.mode === 'fullscreen') {
        const r = fullscreenRect();
        return { ...win, ...r, reqWidth: r.width, reqHeight: r.height };
    }
    if (win.mode === 'zoom') {
        const r = zoomRect();
        return { ...win, ...r, reqWidth: r.width, reqHeight: r.height };
    }
    const { w: vw, h: vh } = viewportSize();
    const maxW = Math.max(MIN_WIDTH, vw - VIEWPORT_MARGIN * 2);
    const maxH = Math.max(MIN_HEIGHT, vh - VIEWPORT_MARGIN * 2);
    const reqWidth = win.reqWidth ?? win.width;
    const reqHeight = win.reqHeight ?? win.height;
    const width = Math.min(reqWidth, maxW);
    const height = Math.min(reqHeight, maxH);
    return clampPosition({ ...win, reqWidth, reqHeight, width, height });
}

// Rect "zoom" (double-click titlebar): isi area desktop TAPI sisakan dock kiri
// tetap terlihat. Mengukur elemen dock live supaya offset kiri akurat (pola sama
// computeGenieOrigin di Window.svelte); fallback 96px kalau dock belum di DOM.
function zoomRect() {
    const { w: vw, h: vh } = viewportSize();
    const dock = typeof document !== 'undefined' ? document.querySelector('.desktop-dock') : null;
    const x = dock ? Math.round(dock.getBoundingClientRect().right + ZOOM_GAP) : 88;
    // Mepet: atas/kanan/bawah nempel tepi layar, cuma kiri yang sisakan dock.
    return {
        x,
        y: 0,
        width: Math.max(MIN_WIDTH, vw - x),
        height: Math.max(MIN_HEIGHT, vh),
    };
}

// Rect "full-screen" (tombol hijau): edge-to-edge total, keluar dari desktop.
function fullscreenRect() {
    const { w: vw, h: vh } = viewportSize();
    return { x: 0, y: 0, width: vw, height: vh };
}

function loadPersisted() {
    try {
        const raw = localStorage.getItem(STORAGE_KEY);
        return raw ? JSON.parse(raw) : [];
    } catch (e) {
        warn('windowStore', 'cache localStorage window korup, dibuang', e);
        return [];
    }
}

// Space aktif dipersist sebagai windowUid (id window itu sendiri) — bukan lagi
// indeks array. `id` window sekarang UUID stabil sepanjang hidup window (lihat
// openWindow/hydrate di bawah), jadi bisa dipakai langsung tanpa terjemahan.
function loadPersistedSpaceId() {
    try {
        const raw = localStorage.getItem(STORAGE_SPACE_KEY);
        return raw ? JSON.parse(raw) : null;
    } catch (e) {
        warn('windowStore', 'cache localStorage space aktif korup, dibuang', e);
        return null;
    }
}

// Validasi space tersimpan masih menunjuk window full-screen yang benar-benar ada
// di list (kalau tidak, anggap desktop biasa).
function validSpaceId(list, id) {
    const w = id ? list.find((x) => x.id === id) : null;
    return w && w.mode === 'fullscreen' ? w.id : null;
}

// Geometri chrome window (footer + inspector) yang IKUT PERSIST — beda dari isinya,
// yang transient dan hidup di windowChromeStore.js. Disimpan per WINDOW, bukan per
// plugin: dua window dari plugin yang sama boleh punya lebar inspector berbeda
// (karena itu tidak memakai lib/sidebarWidth.js yang berkunci slug plugin).
const INSPECTOR_MIN = 240;
const INSPECTOR_MAX = 640;
// null = plugin belum pernah mengusulkan lebar & user belum pernah menyeret; panel
// memakai lebar default dari CSS. Dibedakan dari angka supaya usulan `width` plugin
// di open() tidak pernah menimpa lebar hasil seretan user.
function normalizeChrome(chrome) {
    return {
        // Dibulatkan: seretan pointer menghasilkan pecahan piksel, dan angka
        // pecahan itu ikut ter-persist & terkirim tiap PUT tanpa memberi apa pun.
        inspectorWidth: Number.isFinite(chrome?.inspectorWidth)
            ? Math.round(Math.min(INSPECTOR_MAX, Math.max(INSPECTOR_MIN, chrome.inspectorWidth)))
            : null,
        inspectorCollapsed: !!chrome?.inspectorCollapsed,
    };
}

// Layout tersimpan bisa saja dibuat di layar lebih besar / posisi lain — clamp
// ulang saat load supaya tak ada window yang restore ke luar layar.
const initial = loadPersisted().map(fitToViewport).map((w) => ({
    ...w,
    parentWindowId: w.parentWindowId ?? null,
    args: restoredWindowArgs(w.args),
    chrome: normalizeChrome(w.chrome),
}));

let nextZ = 0;

function recomputeCounters(list) {
    nextZ = 1 + list.reduce((max, w) => Math.max(max, w.zIndex), 0);
}

recomputeCounters(initial);

export const windows = writable(initial);

// "Space" aktif di sistem scrolling full-screen. `null` = desktop biasa (semua
// window normal/zoom tampil, window full-screen disembunyikan). Nilai `id` =
// satu window full-screen ditampilkan penuh, sisanya disembunyikan. Urutan space
// = [null, ...(window full-screen non-minimized, urut id)] — desktop selalu di
// "paling atas". Nilai awal dipulihkan dari cache localStorage (anti-flash);
// server meng-override sesudah fetch (lihat hydration di bawah).
export const activeSpaceId = writable(validSpaceId(initial, loadPersistedSpaceId()));

windows.subscribe((list) => {
    try {
        localStorage.setItem(STORAGE_KEY, JSON.stringify(list));
    } catch {
        // localStorage tidak tersedia (private mode dsb) — layout cukup tidak ter-persist.
    }
});

// Cache windowUid space aktif ke localStorage tiap berubah (anti-flash saat reload).
activeSpaceId.subscribe((id) => {
    try {
        localStorage.setItem(STORAGE_SPACE_KEY, JSON.stringify(id ?? null));
    } catch {
        // localStorage tak tersedia — abaikan.
    }
});

// Terapkan state window dari server (bentuk respons GET/PUT window-layout, atau
// payload event broadcast realtime — sama persis) ke store lokal. Dipakai baik
// oleh hydrate awal di bawah maupun handler broadcast Reverb (lihat subscription
// window.Echo.channel('window-layout') di bagian bawah file ini).
export function applyServerState(data) {
    if (!Array.isArray(data.windows)) return;
    // Migrasi lunak: layout tersimpan dari SEBELUM windowUid ada (skema id-by-index
    // lama) tidak punya field ini — generate sekali di sini supaya tidak semua window
    // jatuh ke id yang sama (undefined → Svelte each_key_duplicate). `healed` dipakai
    // untuk langsung nge-PUT balik id yang baru digenerate, supaya sesi/tab lain tidak
    // masing-masing menggenerate id acak berbeda untuk window yang sama.
    let healed = false;
    const hydrated = data.windows.map((w) => fitToViewport({
        id: w.windowUid ?? (() => { healed = true; return randomId(); })(),
        pluginSlug: w.pluginSlug,
        title: w.title ?? '',
        instanceKey: w.instanceKey ?? null,
        parentWindowId: w.parentWindowId ?? null,
        args: restoredWindowArgs(w.args),
        x: w.x,
        y: w.y,
        width: w.width,
        height: w.height,
        zIndex: w.zIndex,
        minimized: !!w.minimized,
        mode: w.mode ?? 'normal',
        restore: w.restore ?? null,
        chrome: normalizeChrome(w.chrome),
    }));
    recomputeCounters(hydrated);
    windows.set(hydrated);
    // Pulihkan space aktif terakhir dari server (windowUid langsung, bukan indeks).
    activeSpaceId.set(validSpaceId(hydrated, data.activeSpace ?? null));
    // Sembuhkan data lama: tulis balik windowUid yang baru digenerate supaya PUT
    // berikutnya (dan tab lain via broadcast) tidak lagi menghadapi window tanpa id.
    if (healed) saveWindowLayout();
}

// Identitas tab ini — dikirim tiap PUT sebagai `originId` supaya event broadcast
// realtime yang dipantulkan balik server bisa diabaikan oleh tab pengirimnya
// sendiri (tab ini sudah apply perubahan secara optimistic secara lokal).
export const clientId = randomId();

// True selama drag/resize berlangsung (di-set dari Window.svelte startDrag/
// startResize..stopDrag/stopResize). Broadcast masuk dari tab lain DITUNDA
// selama ini — kalau langsung di-apply, posisi window yang sedang ditarik user
// akan "disentak" balik oleh state lama tiap event masuk. Broadcast berikutnya
// otomatis menyusul begitu gesture commit (stopDrag/stopResize memanggil
// saveWindowLayout, yang balik memicu event ini di semua tab lain).
let gestureActive = false;
export function setGestureActive(active) {
    gestureActive = active;
}

// Server (Setting `window_layout`) adalah sumber kebenaran FINAL — localStorage di
// atas cuma cache anti-flash biar render awal instan (pola sama themeStore.js).
// Window dibuka plugin/widget mana pun bisa dibaca kapan saja lewat MCP
// get_desktop_context tanpa bergantung snapshot yang menumpang pesan chat.
fetch(API_URL)
    .then((r) => r.json())
    .then((data) => applyServerState(data))
    .catch(swallow('windowStore', 'gagal memuat window-layout — pakai cache localStorage'));

// Sinkronisasi realtime antar tab/desktop — channel publik (bukan private, project
// ini single-user/no-auth). Server memancarkan event ini tiap commit window_layout
// (lihat WindowLayoutUpdated::dispatch di WindowLayoutController::update &
// WindowLayout::remove). Tab pengirim mengabaikan gemanya sendiri via originId;
// tab lain langsung rehydrate lewat applyServerState yang sama dipakai load awal.
if (typeof window !== 'undefined' && typeof window.Echo !== 'undefined') {
    window.Echo.channel('window-layout').listen('.window-layout.updated', (data) => {
        if (data.originId && data.originId === clientId) return;
        if (gestureActive) return;
        applyServerState(data);
    });
}

// Kirim state window LENGKAP saat ini ke server — dipanggil di titik commit
// (buka/tutup/fokus/minimize/restore, dan pointerup drag/resize di Window.svelte),
// BUKAN di dalam moveWindow/resizeWindow (dipanggil terus-menerus saat drag,
// akan membanjiri network kalau ikut nge-PUT tiap piksel gerak).

export function buildWindowLayoutPayload() {
    return {
        windows: get(windows).map((w) => ({
            windowUid: w.id,
            pluginSlug: w.pluginSlug,
            instanceKey: w.instanceKey,
            parentWindowId: w.parentWindowId ?? null,
            title: w.title,
            x: w.x,
            y: w.y,
            width: w.width,
            height: w.height,
            zIndex: w.zIndex,
            minimized: w.minimized,
            args: w.args,
            mode: w.mode ?? 'normal',
            restore: w.restore ?? null,
            chrome: w.chrome ?? null,
        })),
        // windowUid window yang jadi space aktif (null = desktop) — biar reload/pindah
        // browser balik ke tampilan full-screen yang sama.
        activeSpace: get(activeSpaceId),
        viewport: (({ w, h }) => ({ width: w, height: h }))(viewportSize()),
        originId: clientId,
    };
}

export async function saveWindowLayout() {
    try {
        await fetch(API_URL, {
            method: 'PUT',
            headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
            body: JSON.stringify(buildWindowLayoutPayload()),
        });
    } catch (e) {
        // Gagal simpan — state lokal tetap kepakai di sesi ini, cuma tak ter-persist ke server.
        warn('windowStore', 'gagal menyimpan window-layout', e);
    }
}

// Flush terakhir saat tab ditutup/reload — `saveWindowLayout()` biasa pakai
// `fetch` tanpa `keepalive`, bisa terputus kalau browser keburu unload di
// tengah request (server lalu menyimpan state basi, memicu ketidakcocokan
// id/pluginSlug saat window lain di-hydrate berikutnya). `keepalive` menjamin
// request tetap terkirim walau halaman sudah dibongkar.
if (typeof window !== 'undefined') {
    window.addEventListener('beforeunload', () => {
        try {
            fetch(API_URL, {
                method: 'PUT',
                headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
                body: JSON.stringify(buildWindowLayoutPayload()),
                keepalive: true,
            });
        } catch (e) {
            // Abaikan — upaya terakhir saja, bukan jaminan.
            warn('windowStore', 'flush beforeunload window-layout gagal', e);
        }
    });
}

const windowArgs = createWindowArgsChannel();

/** Langganan args baru untuk window `id` yang sudah hidup (dipakai `ctx.window.onArgs`); kembalikan pelepasnya. */
export function onWindowArgs(id, callback) {
    return windowArgs.subscribe(id, callback);
}

export function clearWindowArgListeners(id) {
    windowArgs.clear(id);
}

/** Ganti args window `id` tanpa memfokuskan dan tanpa memanggil `onArgs`; `false` (tanpa simpan layout) bila window tak ada atau args ditolak `cloneWindowArgs`. */
export function setWindowArgs(id, rawArgs) {
    if (!get(windows).some((w) => w.id === id)) return false;
    const args = cloneWindowArgs(rawArgs);
    if (args === undefined) return false;
    windows.update((list) => list.map((w) => (w.id === id ? { ...w, args } : w)));
    saveWindowLayout();
    return true;
}

export function openWindow({ pluginSlug, title, width = 480, height = 360, args: rawArgs, instanceKey, parentWindowId = null }) {
    const args = cloneWindowArgs(rawArgs);
    // Dedup: default satu window per plugin/widget (klik ulang = fokus/restore).
    // Kalau `instanceKey` diberikan, dedup pakai pluginSlug+instanceKey → plugin
    // bisa punya BANYAK window sekaligus dengan konteks berbeda (mis. terminal
    // per-project, instanceKey = id project). `args` (data polos) diteruskan ke
    // mount() plugin lewat ctx dan ikut persist di localStorage; window yang sudah
    // ada menerima args barunya lewat ctx.window.onArgs (args lama diganti, bukan digabung).
    const existing = get(windows).find(
        (w) => w.pluginSlug === pluginSlug && (w.instanceKey ?? null) === (instanceKey ?? null),
    );
    if (existing) {
        // `undefined` = pemanggil tak membawa args (klik dock); `null` sah sebagai "kosongkan".
        if (args !== undefined) {
            windows.update((list) => list.map((w) => (w.id === existing.id ? { ...w, args } : w)));
        }
        restoreWindow(existing.id);
        if (args !== undefined) windowArgs.deliver(existing.id, args);
        return existing.id;
    }

    const parent = parentWindowId ? get(windows).find((w) => w.id === parentWindowId) : null;
    if (parent && parent.mode === 'fullscreen') {
        // Tetap di space parent agar child window langsung terlihat di atas app full-screen
        activeSpaceId.set(parent.id);
    } else {
        // Window baru selalu lahir "normal" di desktop biasa — kalau lagi di sebuah
        // full-screen space, balik dulu ke desktop supaya window baru terlihat.
        activeSpaceId.set(null);
    }

    // UUID stabil sepanjang hidup window — TIDAK PERNAH di-reassign (beda dari
    // skema id-by-index lama yang bisa membuat Svelte keyed-each salah reuse
    // instance Window saat urutan array berubah antara render dari cache vs
    // hydrate server; lihat catatan di applyServerState()).
    const id = randomId();
    const z = nextZ++;
    windows.update((list) => {
        let fitted;
        if (parent) {
            const initialX = Math.round(parent.x + (parent.width - width) / 2);
            const initialY = Math.round(parent.y + (parent.height - height) / 2);
            fitted = fitToViewport({ x: initialX, y: initialY, width, height });
        } else {
            const cascade = (list.length % 6) * 24;
            // Ukuran manifest bisa lebih besar dari layar → fitToViewport yang
            // menentukan ukuran & posisi final yang benar-benar muat.
            fitted = fitToViewport({ x: 80 + cascade, y: 60 + cascade, width, height });
        }
        return [
            ...list,
            {
                id,
                pluginSlug,
                title,
                instanceKey: instanceKey ?? null,
                parentWindowId: parent ? parent.id : null,
                args: args ?? null,
                ...fitted,
                zIndex: z,
                minimized: false,
                mode: 'normal',
                restore: null,
                chrome: normalizeChrome(null),
            },
        ];
    });
    saveWindowLayout();
    return id;
}

/**
 * Ubah geometri chrome window (lebar / lipat inspector).
 *
 * `opts.onlyIfUnset` = usulan, bukan perintah: dipakai `inspector.open({ width })`
 * supaya lebar bawaan plugin TIDAK menimpa lebar yang pernah diseret user.
 * `opts.commit` = tulis ke server sekarang; dilewati selama pointermove seretan
 * (commit sekali di pointerup saja, pola sama drag/resize window).
 */
export function setInspectorChrome(id, changes, opts = {}) {
    let changed = false;
    windows.update((list) => list.map((w) => {
        if (w.id !== id) return w;
        const chrome = normalizeChrome(w.chrome);
        if (opts.onlyIfUnset && chrome.inspectorWidth !== null) return w;
        // `in`, bukan `??` — `width: null` adalah perintah SAH "balik ke lebar
        // default" (dobel-klik pegangan), bukan "tidak diubah".
        const next = normalizeChrome({
            inspectorWidth: 'width' in changes ? changes.width : chrome.inspectorWidth,
            inspectorCollapsed: 'collapsed' in changes ? changes.collapsed : chrome.inspectorCollapsed,
        });
        if (next.inspectorWidth === chrome.inspectorWidth && next.inspectorCollapsed === chrome.inspectorCollapsed) return w;
        changed = true;
        return { ...w, chrome: next };
    }));
    // `commit: true` = titik commit gestur (pointerup), WAJIB menyimpan walau
    // panggilan ini sendiri tak mengubah apa-apa: nilai finalnya sudah lebih dulu
    // ditulis oleh pointermove terakhir (commit:false), jadi kalau penyimpanan
    // digantungkan pada `changed`, seretan tak pernah sampai ke server sama sekali
    // dan lebarnya cuma hidup di localStorage.
    if (opts.commit === true || (changed && opts.commit !== false)) saveWindowLayout();
}

export function closeWindow(id) {
    const list = get(windows);
    const targetWin = list.find((w) => w.id === id);
    const parentId = targetWin?.parentWindowId ?? null;
    const parent = parentId ? list.find((w) => w.id === parentId) : null;

    // Kalau yang ditutup sedang jadi space aktif:
    // jika punya parent yang fullscreen, balik ke space parent; jika tidak, balik ke desktop biasa.
    if (get(activeSpaceId) === id) {
        if (parent && parent.mode === 'fullscreen') {
            activeSpaceId.set(parent.id);
        } else {
            activeSpaceId.set(null);
        }
    }

    windows.update((l) => l.filter((w) => w.id !== id));
    windowArgs.clear(id);
    saveWindowLayout();

    // Refokus parent window bila ada & tidak diminimize
    if (parentId && parent && !parent.minimized) {
        focusWindow(parentId);
        if (parent.mode === 'fullscreen') {
            activeSpaceId.set(parent.id);
        }
    }
}

export function focusWindow(id) {
    const z = nextZ++;
    windows.update((list) => {
        const target = list.find((w) => w.id === id);
        if (!target) return list;
        const children = list.filter((w) => w.parentWindowId === id && !w.minimized);
        let currentZ = z;
        return list.map((w) => {
            if (w.id === id) return { ...w, zIndex: currentZ };
            const isChild = children.some((c) => c.id === w.id);
            if (isChild) return { ...w, zIndex: ++currentZ };
            return w;
        });
    });
    saveWindowLayout();
}

/**
 * Store<boolean> reaktif: apakah window `id` sedang FOKUS di dalam desktop —
 * paling atas (zIndex tertinggi antar window non-minimized) & tidak diminimize.
 * Definisinya sengaja sama dengan `topZIndex`/`is-active` di Desktop.svelte supaya
 * satu sumber kebenaran. Dipakai plugin (mis. DChat) untuk perilaku JUJUR "hanya
 * berlaku saat window benar-benar dilihat" — read-receipt, garis belum-dibaca.
 * Catatan: ini fokus DI DALAM desktop; fokus OS/tab browser (alt-tab keluar,
 * tab disembunyikan) terpisah — cek `document.hasFocus()`/`visibilitychange`
 * di sisi konsumen dan gabungkan keduanya.
 */
export function windowFocused(id) {
    return derived([windows, activeSpaceId], ([$list, $space]) => {
        const me = $list.find((w) => w.id === id);
        if (!me || me.minimized) return false;
        // Window fullscreen menempati "space"-nya sendiri (bidang vertikal terpisah,
        // lihat spaceShift di Window.svelte) — hanya benar-benar TERLIHAT saat
        // space-nya yang aktif. Saat user exitSpace/pindah space, window fullscreen
        // tetap non-minimized & ber-zIndex tinggi tapi tergeser keluar layar; jadi
        // JANGAN anggap fokus kecuali space-nya aktif.
        if (me.mode === 'fullscreen') return $space === id;
        // Window normal ada di bidang desktop — tersembunyi saat ada space fullscreen
        // yang sedang aktif.
        if ($space !== null) return false;
        // Fokus = paling atas antar window desktop (non-fullscreen, non-minimize).
        const top = Math.max(
            0,
            ...$list.filter((w) => !w.minimized && w.mode !== 'fullscreen').map((w) => w.zIndex),
        );
        return me.zIndex === top;
    });
}

export function moveWindow(id, x, y) {
    // Drag manual = window jadi "normal" di ukuran/posisi itu (lepas dari zoom).
    windows.update((list) => list.map((w) => (w.id === id ? clampPosition({ ...w, x, y, mode: 'normal', restore: null }) : w)));
}

export function resizeWindow(id, width, height) {
    windows.update((list) =>
        list.map((w) =>
            w.id === id
                ? fitToViewport({ ...w, reqWidth: Math.max(MIN_WIDTH, width), reqHeight: Math.max(MIN_HEIGHT, height) })
                : w,
        ),
    );
}

// Resize dari sisi/sudut manapun (dir berisi kombinasi 'n'/'s'/'e'/'w', mis. 'nw').
// Beda dari resizeWindow (yang cuma nambah width/height dari pojok kanan-bawah):
// sisi kiri/atas ikut menggeser x/y supaya sisi yang TIDAK di-drag tetap diam di
// tempat — clamping ke MIN_WIDTH/MIN_HEIGHT juga menyesuaikan x/y biar window tidak
// "meloncat" saat mentok ukuran minimum sambil drag dari kiri/atas.
export function resizeWindowFromEdge(id, dir, rect) {
    windows.update((list) =>
        list.map((w) => {
            if (w.id !== id) return w;
            let { x, y, width, height } = rect;
            const { w: vw, h: vh } = viewportSize();

            // Clamp tiap tepi ke dalam viewport dengan tepi SEBERANG sebagai jangkar:
            // kurangi ukuran, jangan geser tepi yang tidak sedang di-drag. (Pola lama
            // — clampPosition di akhir — cuma menggeser x/y tanpa mengecilkan width,
            // jadi menarik sisi kiri melewati tepi malah menggeser sisi kanan.)
            if (x < VIEWPORT_MARGIN) { width -= VIEWPORT_MARGIN - x; x = VIEWPORT_MARGIN; }
            if (y < VIEWPORT_MARGIN) { height -= VIEWPORT_MARGIN - y; y = VIEWPORT_MARGIN; }
            if (x + width > vw - VIEWPORT_MARGIN) width = vw - VIEWPORT_MARGIN - x;
            if (y + height > vh - VIEWPORT_MARGIN) height = vh - VIEWPORT_MARGIN - y;

            // Ukuran minimum terakhir — geser jangkar sesuai sisi yang di-drag.
            if (width < MIN_WIDTH) {
                if (dir.includes('w')) x -= MIN_WIDTH - width;
                width = MIN_WIDTH;
            }
            if (height < MIN_HEIGHT) {
                if (dir.includes('n')) y -= MIN_HEIGHT - height;
                height = MIN_HEIGHT;
            }
            // Ukuran hasil drag = ukuran yang diminta user (edge-drag inheren tak
            // bisa minta > viewport, jadi req == rendered di sini). Resize manual
            // juga melepas mode zoom → jadi window "normal" di ukuran itu.
            return { ...w, x, y, width, height, reqWidth: width, reqHeight: height, mode: 'normal', restore: null };
        }),
    );
}

// Snapshot rect "normal" untuk dipulihkan nanti (dipakai saat masuk zoom/fullscreen).
function snapshotRect(w) {
    return { x: w.x, y: w.y, width: w.width, height: w.height };
}

// Double-click titlebar. Membesarkan window mengisi area desktop (dock tetap
// terlihat) — tetap window floating biasa, TIDAK masuk sistem Spaces.
export function toggleZoom(id) {
    windows.update((list) =>
        list.map((w) => {
            if (w.id !== id) return w;
            if (w.mode === 'zoom') {
                const r = w.restore ?? snapshotRect(w);
                return fitToViewport({ ...w, mode: 'normal', restore: null, reqWidth: r.width, reqHeight: r.height, ...r });
            }
            // Dari normal → simpan restore; dari fullscreen → pertahankan restore lama.
            const restore = w.mode === 'normal' ? snapshotRect(w) : w.restore;
            const r = zoomRect();
            return { ...w, mode: 'zoom', restore, ...r, reqWidth: r.width, reqHeight: r.height };
        }),
    );
    // Zoom bukan bagian Spaces — pastikan kembali ke desktop biasa.
    if (get(activeSpaceId) === id) activeSpaceId.set(null);
    focusWindow(id);
    saveWindowLayout();
}

// Tombol hijau (●). Full-screen edge-to-edge + masuk sistem scrolling Spaces.
export function toggleFullscreen(id) {
    let willEnter = false;
    windows.update((list) =>
        list.map((w) => {
            if (w.id !== id) return w;
            if (w.mode === 'fullscreen') {
                const r = w.restore ?? snapshotRect(w);
                return fitToViewport({ ...w, mode: 'normal', restore: null, reqWidth: r.width, reqHeight: r.height, ...r });
            }
            willEnter = true;
            const restore = w.mode === 'normal' ? snapshotRect(w) : w.restore;
            const r = fullscreenRect();
            return { ...w, mode: 'fullscreen', restore, ...r, reqWidth: r.width, reqHeight: r.height };
        }),
    );
    // Masuk full-screen → langsung tampilkan space-nya; keluar → balik ke desktop.
    activeSpaceId.set(willEnter ? id : null);
    if (willEnter) focusWindow(id);
    saveWindowLayout();
}

// Urutan space untuk sistem scrolling: [null (desktop), ...window full-screen
// non-minimized urut kemunculan di array (= urutan dibuka; id sekarang UUID,
// tidak lagi bisa diurutkan numerik — array `windows` sudah insertion-order).
// Desktop selalu "paling atas".
function spaceSequence() {
    const fs = get(windows)
        .filter((w) => w.mode === 'fullscreen' && !w.minimized)
        .map((w) => w.id);
    return [null, ...fs];
}

// Pindah space relatif (+1 = ke bawah/ke app berikutnya, -1 = ke atas/desktop).
export function goToSpace(dir) {
    const seq = spaceSequence();
    if (seq.length <= 1) return; // tak ada window full-screen → tak ada yang dipindah
    const cur = get(activeSpaceId);
    let idx = seq.indexOf(cur);
    if (idx === -1) idx = 0; // space aktif hilang (mis. ditutup) → anggap dari desktop
    const next = Math.min(seq.length - 1, Math.max(0, idx + dir));
    const target = seq[next];
    activeSpaceId.set(target);
    if (target != null) focusWindow(target); // focusWindow ikut saveWindowLayout
    else saveWindowLayout(); // balik ke desktop → tetap persist space aktif = null
}

// Keluar dari space, balik ke desktop biasa (dipakai tombol Esc). Persist juga.
export function exitSpace() {
    if (get(activeSpaceId) == null) return;
    activeSpaceId.set(null);
    saveWindowLayout();
}

export function toggleMinimize(id) {
    // Minimize window full-screen yang sedang jadi space aktif → balik ke desktop
    // biasa (kalau tidak, activeSpaceId nyangkut di window tersembunyi).
    if (get(activeSpaceId) === id) activeSpaceId.set(null);
    windows.update((list) => list.map((w) => (w.id === id ? { ...w, minimized: !w.minimized } : w)));
    saveWindowLayout();
}

export function restoreWindow(id) {
    focusWindow(id);
    windows.update((list) => list.map((w) => (w.id === id ? { ...w, minimized: false } : w)));
    // Restore window full-screen → tampilkan kembali space-nya.
    const w = get(windows).find((x) => x.id === id);
    if (w?.mode === 'fullscreen') activeSpaceId.set(id);
    saveWindowLayout();
}

export function getWindowsForApp(pluginSlug) {
    return get(windows).filter((w) => w.pluginSlug === pluginSlug);
}

export function focusAllWindowsForApp(pluginSlug) {
    getWindowsForApp(pluginSlug).forEach((w) => restoreWindow(w.id));
}

export function hideAllWindowsForApp(pluginSlug) {
    getWindowsForApp(pluginSlug).forEach((w) => {
        if (!w.minimized) toggleMinimize(w.id);
    });
}

export function closeAllWindowsForApp(pluginSlug) {
    getWindowsForApp(pluginSlug).forEach((w) => closeWindow(w.id));
}

// Semua window dijaga tetap muat & utuh saat jendela browser diperkecil —
// tanpa ini, window besar bisa "tertinggal" di luar layar setelah viewport
// menyempit. Di-debounce via rAF supaya tak update store tiap frame resize.
export function clampWindowsToViewport() {
    windows.update((list) => list.map(fitToViewport));
}

if (typeof window !== 'undefined') {
    let raf = 0;
    window.addEventListener('resize', () => {
        cancelAnimationFrame(raf);
        raf = requestAnimationFrame(clampWindowsToViewport);
    });
}
