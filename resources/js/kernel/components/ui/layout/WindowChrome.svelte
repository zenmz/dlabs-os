<!--
  WindowChrome — bingkai visual jendela desktop ala macOS: frame glass + titlebar
  traffic-light (close/min/max) + area body. PRESENTASI murni: geometri (posisi/
  ukuran/z-order), drag, resize, dan minimize/genie tetap milik pemanggil
  (windowStore di kernel). Root mengisi parent (position:absolute; inset:0) — taruh
  dalam kontainer ber-posisi yang mengatur left/top/width/height/transform.

  Props: `title`, `focused` (menyalakan gaya window aktif). Isi lewat <slot />
  (pemanggil menyediakan elemen body sendiri sebagai flex-child — jadi mount-point
  tetap dimiliki & di-`bind:this` pemanggil, bebas dari timing binding lintas
  komponen). Emit: `close`, `minimize`, `fullscreen` (tombol hijau ●),
  `zoom` (double-click titlebar), dan `titlepointerdown` (detail = PointerEvent)
  untuk memulai drag di pemanggil.

  CHROME TAMBAHAN (footer + inspector kanan) — isinya milik plugin lewat
  `ctx.window.*` (windowChromeStore.js), bingkainya milik sini:
  - `status`    = null | { state, left: item[], right: item[] } → baris footer.
    Keduanya flex-child, BUKAN overlay: body window menyusut, jadi baris terakhir
    konten tak mungkin tertutup (cacat `.dlabsos-statusbar` lama yang absolute).
    `status` null = footer tak dirender sama sekali.
  - `inspector` = null | { title, el } → panel kanan; `el` elemen detached yang
    dibuat store dan disisipkan di sini, tempat plugin me-mount komponennya.
  Geometri inspector (lebar, lipat) tetap milik pemanggil — sama seperti geometri
  window: sini cuma emit `inspectorresize` / `inspectorcollapse` / `inspectorclose`.
  Companion "OS window" untuk FloatingPanel (kartu float). @dlabsos/ui.
-->
<script>
    import { createEventDispatcher, onDestroy } from 'svelte';
    import { t } from '../../../lib/i18n/index.js';
    import ChevronLeft from '@lucide/svelte/icons/chevron-left';
    import ChevronRight from '@lucide/svelte/icons/chevron-right';
    import X from '@lucide/svelte/icons/x';
    import WindowFooterItems from './WindowFooterItems.svelte';

    export let title = '';
    export let focused = false;
    export let status = null;
    export let inspector = null;
    export let inspectorWidth = null;
    export let inspectorCollapsed = false;

    const dispatch = createEventDispatcher();

    // Sisipkan elemen kontainer milik store ke dalam bingkai. Lewat action, bukan
    // {@html} atau bind — elemen sudah punya isi hasil mount plugin dan TIDAK boleh
    // dibuat ulang oleh Svelte.
    function graft(node, el) {
        if (el) node.appendChild(el);
        return {
            update(next) {
                if (next && next !== node.firstChild) node.replaceChildren(next);
            },
            // Sengaja tidak menghapus `el` saat destroy: pemiliknya store, dan panel
            // bisa dibongkar-pasang (mis. window pindah space) tanpa isi plugin hilang.
            destroy() {},
        };
    }

    let resizing = false;
    // Pelepas listener seretan yang sedang berjalan. Disimpan di level komponen
    // supaya seretan bisa DIBATALKAN dari luar (komponen dihancurkan) — tanpa ini,
    // menutup window di tengah seretan meninggalkan listener hidup DAN membuat
    // `gestureActive` nyangkut `true`, yang diam-diam membuang semua broadcast
    // window-layout dari tab lain untuk sisa umur halaman.
    let stopResizing = null;

    function onResizeDown(event) {
        event.preventDefault();
        resizing = true;
        const handle = event.currentTarget;
        const pointerId = event.pointerId;
        // Pointer capture: menjamin pointerup/pointercancel SAMPAI ke pegangan ini
        // walau tombol dilepas di luar jendela browser (di atas desktop OS) — kasus
        // yang tanpa capture membuat seretan menggantung selamanya.
        let captured = true;
        try {
            handle.setPointerCapture(pointerId);
        } catch {
            captured = false;
        }
        // Tanpa capture, pegangan cuma selebar 5px — event di luar itu tak akan
        // pernah sampai ke elemennya dan seretan tak punya akhir. Jadi kalau capture
        // ditolak, dengarkan di `window` (jangkauan penuh) alih-alih di pegangan.
        const bus = captured ? handle : window;
        const startX = event.clientX;
        // Lebar TERUKUR, bukan prop `inspectorWidth` — kalau belum pernah diseret
        // nilainya null dan seretan harus mulai dari lebar default yang sedang tampil.
        const startWidth = event.currentTarget.nextElementSibling?.getBoundingClientRect().width ?? 320;
        let lastWidth = startWidth;

        function onMove(e) {
            // Panel di KANAN: geser ke kiri = melebar, jadi deltanya dibalik.
            lastWidth = startWidth + (startX - e.clientX);
            dispatch('inspectorresize', { width: lastWidth, commit: false });
        }

        // Satu jalur akhir untuk SEMUA cara seretan berakhir (pointerup, pointercancel,
        // atau komponen dihancurkan). `commit: true` wajib tetap terkirim walau
        // seretan dibatalkan — itulah yang melepas `gestureActive`.
        const stop = () => {
            // Identitas, bukan sekadar null-check: kalau pointer kedua memulai
            // seretan baru, closure lama tak boleh menjalankan pembersihan milik
            // closure baru (dan meninggalkan listener seretan pertama hidup).
            if (stopResizing !== stop) return;
            stopResizing = null;
            resizing = false;
            try {
                handle.releasePointerCapture(pointerId);
            } catch {
                // Sudah lepas sendiri (mis. pointercancel) — abaikan.
            }
            bus.removeEventListener('pointermove', onMove);
            bus.removeEventListener('pointerup', onEnd);
            bus.removeEventListener('pointercancel', onEnd);
            bus.removeEventListener('lostpointercapture', onEnd);
            // Commit ke server SEKALI di sini, bukan tiap pointermove (pola sama
            // drag/resize window & Sidebar).
            dispatch('inspectorresize', { width: lastWidth, commit: true });
        };
        stopResizing = stop;

        // SENGAJA tidak menghitung ulang lebar dari koordinat event penutup:
        // `lastWidth` sudah dijaga onMove dan persis sama dengan yang DIRENDER.
        // Menghitung ulang dari `pointerup` pernah membuat nilai yang di-commit
        // berbeda dari yang tampil di layar (pointerup bisa membawa clientX yang
        // sama dengan pointerdown), sehingga panel melompat balik ke lebar lama
        // setelah reload.
        function onEnd() {
            stop();
        }

        // Dengan capture aktif, `bus` = pegangan dan semua event pointer dialihkan
        // ke sini ke mana pun kursor bergerak (lihat fallback `window` di atas).
        bus.addEventListener('pointermove', onMove);
        bus.addEventListener('pointerup', onEnd);
        // pointercancel: pointer direbut sistem/gesture OS. Tanpa ini seretan
        // menggantung selamanya karena pointerup tak pernah datang.
        bus.addEventListener('pointercancel', onEnd);
        // lostpointercapture: capture lepas karena pegangannya DIBUANG dari DOM —
        // terjadi kalau panel ditutup/dilipat di tengah seretan (mis. pilihan
        // batal sendiri karena data masuk). Tanpa ini pointerup tak pernah sampai
        // ke elemen yang sudah lepas, dan `gestureActive` nyangkut `true` —
        // membuang semua broadcast window-layout untuk sisa umur halaman.
        bus.addEventListener('lostpointercapture', onEnd);
    }

    /**
     * Jaring pengaman terakhir: pegangan hidup di dalam `{#if}`, jadi ia bisa
     * dibongkar tanpa WindowChrome ikut hancur — `onDestroy` komponen saja TIDAK
     * menangkap kasus itu. Action ini terikat pada elemen pegangannya sendiri.
     */
    function resizeGuard() {
        return { destroy: () => stopResizing?.() };
    }

    onDestroy(() => stopResizing?.());
</script>

<div class="dlabsos-window" class:is-focused={focused}>
    <div
        class="dlabsos-window-titlebar"
        on:pointerdown={(e) => dispatch('titlepointerdown', e)}
        on:dblclick={(e) => { if (!e.target.closest('.dlabsos-window-dot')) dispatch('zoom'); }}
    >
        <div class="dlabsos-window-dots">
            <button class="dlabsos-window-dot dot-close" on:click={() => dispatch('close')} aria-label={$t('window.close')}>
                <svg class="dot-icon" viewBox="0 0 8 8" aria-hidden="true">
                    <path d="M1.5 1.5L6.5 6.5M6.5 1.5L1.5 6.5" stroke="rgb(77 13 4 / 0.7)" stroke-width="1.2" stroke-linecap="round" />
                </svg>
            </button>
            <button class="dlabsos-window-dot dot-min" on:click={() => dispatch('minimize')} aria-label={$t('window.minimize')}>
                <svg class="dot-icon" viewBox="0 0 8 8" aria-hidden="true">
                    <path d="M1.5 4H6.5" stroke="rgb(90 59 3 / 0.7)" stroke-width="1.2" stroke-linecap="round" />
                </svg>
            </button>
            <button class="dlabsos-window-dot dot-max" on:click={() => dispatch('fullscreen')} aria-label={$t('window.fullscreen')}>
                <svg class="dot-icon" viewBox="0 0 8 8" aria-hidden="true">
                    <path d="M4 1.5V6.5M1.5 4H6.5" stroke="rgb(6 66 6 / 0.7)" stroke-width="1.2" stroke-linecap="round" />
                </svg>
            </button>
        </div>
        <span class="dlabsos-window-title">{title}</span>
    </div>

    <div class="dlabsos-window-main">
        <slot />

        {#if inspector}
            {#if !inspectorCollapsed}
                <!-- Pegangan seret = SIBLING <aside>, bukan anaknya: kalau di dalam
                     panel yang overflow-y:auto, ia ikut menggulung bersama isi
                     (pelajaran yang sama sudah dicatat di Sidebar.svelte). -->
                <!-- svelte-ignore a11y-no-static-element-interactions -->
                <div
                    class="dlabsos-window-inspector-resizer"
                    class:is-active={resizing}
                    use:resizeGuard
                    on:pointerdown={onResizeDown}
                    on:dblclick={() => dispatch('inspectorresize', { width: null, commit: true })}
                ></div>
                <aside class="dlabsos-window-inspector" style:width={inspectorWidth ? `${inspectorWidth}px` : null}>
                    <header class="dlabsos-window-inspector-head">
                        <span class="dlabsos-window-inspector-title" title={inspector.title}>{inspector.title}</span>
                        <button
                            class="dlabsos-window-inspector-btn"
                            on:click={() => dispatch('inspectorcollapse', true)}
                            aria-label={$t('window.collapsePanel')}
                            title={$t('window.collapsePanel')}
                        ><ChevronRight size={13} strokeWidth={1.8} /></button>
                        <button
                            class="dlabsos-window-inspector-btn"
                            on:click={() => dispatch('inspectorclose')}
                            aria-label={$t('window.closePanel')}
                            title={$t('window.closePanel')}
                        ><X size={13} strokeWidth={1.8} /></button>
                    </header>
                    <div class="dlabsos-window-inspector-body" use:graft={inspector.el}></div>
                </aside>
            {:else}
                <!-- Terlipat: sisakan lidah tipis di tepi, kalau tidak panel yang
                     dilipat mustahil dibuka lagi tanpa memilih ulang item. -->
                <button
                    class="dlabsos-window-inspector-tab"
                    on:click={() => dispatch('inspectorcollapse', false)}
                    aria-label={$t('window.openPanel')}
                    title={inspector.title || $t('window.openPanel')}
                ><ChevronLeft size={13} strokeWidth={1.8} /></button>
            {/if}
        {/if}
    </div>

    {#if status}
        <footer
            class="dlabsos-window-footer"
            class:is-done={status.state === 'done'}
            class:is-failed={status.state === 'failed'}
        >
            <div class="dlabsos-window-footer-side"><WindowFooterItems items={status.left} /></div>
            <div class="dlabsos-window-footer-side"><WindowFooterItems items={status.right} /></div>
        </footer>
    {/if}
</div>

<style>
    .dlabsos-window {
        position: absolute;
        inset: 0;
        display: flex;
        flex-direction: column;
        border-radius: var(--dlabsos-radius-xl);
        overflow: hidden;
        border: 1px solid var(--dlabsos-surface-border);
        background: var(--dlabsos-surface);
        backdrop-filter: blur(4px) saturate(180%);
        box-shadow: var(--dlabsos-window-shadow);
    }

    .dlabsos-window.is-focused {
        background: var(--dlabsos-surface-strong);
        backdrop-filter: none;
        box-shadow: var(--dlabsos-window-shadow-focused);
    }

    /* Card, code, dan kontrol ikut kaca di window tak fokus; fokus & fullscreen tetap opak. Elemen mengambang memakai token *-solid. */
    :global(.desktop-window:not(.is-fullscreen)) .dlabsos-window:not(.is-focused) {
        --dlabsos-panel-bg: rgb(255 255 255 / 0.55);
        --dlabsos-panel-bg-muted: rgb(248 250 252 / 0.45);
        --dlabsos-input-bg: rgb(255 255 255 / 0.5);
    }

    :global(body[data-theme='dark'] .desktop-window:not(.is-fullscreen)) .dlabsos-window:not(.is-focused) {
        --dlabsos-panel-bg: rgb(20 26 34 / 0.55);
        --dlabsos-panel-bg-muted: rgb(26 33 43 / 0.45);
        --dlabsos-input-bg: rgb(10 15 21 / 0.5);
    }

    .dlabsos-window-titlebar {
        display: flex;
        align-items: center;
        gap: 0.6rem;
        padding: 0.6rem 0.85rem;
        /* Solid, bukan --dlabsos-divider (putih 50%, token untuk chrome glass):
           window yang fokus berlatar --dlabsos-surface-strong = putih opak di
           light mode, jadi garis putih-di-atas-putih hilang sama sekali. */
        border-bottom: 1px solid var(--dlabsos-divider-solid);
        cursor: grab;
        user-select: none;
    }

    .dlabsos-window-titlebar:active {
        cursor: grabbing;
    }

    .dlabsos-window-dots {
        display: flex;
        gap: clamp(0.4rem, 0.55vw, 0.5rem);
    }

    .dlabsos-window-dot {
        display: flex;
        align-items: center;
        justify-content: center;
        width: clamp(0.8rem, 1vw, 0.95rem);
        height: clamp(0.8rem, 1vw, 0.95rem);
        border-radius: 9999px;
        border: none;
        padding: 0;
        cursor: pointer;
    }

    .dot-close { background: var(--dlabsos-window-close); }
    .dot-min { background: var(--dlabsos-window-min); }
    .dot-max { background: var(--dlabsos-window-max); }

    .dot-icon {
        width: 55%;
        height: 55%;
        opacity: 0;
        transition: opacity 0.1s ease;
        pointer-events: none;
    }

    .dlabsos-window-dots:hover .dot-icon {
        opacity: 1;
    }

    .dlabsos-window-title {
        font-size: 0.75rem;
        font-weight: 600;
        color: var(--dlabsos-text);
        margin: 0 auto;
        transform: translateX(-0.9rem);
    }

    /* Baris utama: body plugin + panel inspector bersebelahan. `min-height: 0`
       wajib — tanpa itu flex-child setinggi isinya dan footer terdorong keluar. */
    .dlabsos-window-main {
        display: flex;
        flex: 1;
        min-height: 0;
        min-width: 0;
    }

    /* ---- Inspector (panel kanan) ---- */

    .dlabsos-window-inspector {
        /* Lebar default; ditimpa inline (px) begitu user menyeret atau ada lebar
           tersimpan di window_layout. flex:none supaya ia tidak ikut menyusut saat
           konten body melebar. */
        width: 20rem;
        flex: none;
        display: flex;
        flex-direction: column;
        min-height: 0;
        /* Solid, bukan --dlabsos-divider (putih 50%): alasan sama dengan titlebar &
           sidebar — garis putih di atas panel terang praktis tak terlihat, padahal
           tepi ini adalah afordans seret. */
        border-left: 1px solid var(--dlabsos-divider-solid);
    }

    .dlabsos-window-inspector-head {
        display: flex;
        align-items: center;
        gap: var(--dlabsos-space-1);
        padding: 0.45rem 0.5rem 0.45rem 0.75rem;
        border-bottom: 1px solid var(--dlabsos-divider-solid);
        flex: none;
    }

    .dlabsos-window-inspector-title {
        flex: 1;
        min-width: 0;
        font-size: var(--dlabsos-fs-sm);
        font-weight: var(--dlabsos-fw-semibold);
        color: var(--dlabsos-text);
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
    }

    .dlabsos-window-inspector-btn {
        display: flex;
        align-items: center;
        justify-content: center;
        width: 1.35rem;
        height: 1.35rem;
        flex: none;
        padding: 0;
        border: none;
        border-radius: var(--dlabsos-radius-sm);
        background: transparent;
        color: var(--dlabsos-text-muted);
        cursor: pointer;
    }

    .dlabsos-window-inspector-btn:hover {
        background: var(--dlabsos-surface-hover);
        color: var(--dlabsos-text);
    }

    /* Pemilik scroll panel. Body window sendiri `overflow: clip` (bukan scroll
       container), jadi scroll HARUS dimiliki elemen di dalam sini. */
    .dlabsos-window-inspector-body {
        flex: 1;
        min-height: 0;
        overflow-y: auto;
    }

    .dlabsos-window-inspector-resizer {
        width: 5px;
        flex: none;
        margin-right: -2px;
        cursor: col-resize;
        z-index: 1;
        background: transparent;
        transition: background 0.12s ease;
    }

    .dlabsos-window-inspector-resizer:hover,
    .dlabsos-window-inspector-resizer.is-active {
        background: rgb(var(--dlabsos-blue-rgb) / 0.6);
    }

    .dlabsos-window-inspector-tab {
        flex: none;
        width: 1.1rem;
        display: flex;
        align-items: center;
        justify-content: center;
        padding: 0;
        border: none;
        border-left: 1px solid var(--dlabsos-divider-solid);
        background: transparent;
        color: var(--dlabsos-text-muted);
        cursor: pointer;
    }

    .dlabsos-window-inspector-tab:hover {
        background: var(--dlabsos-surface-hover);
        color: var(--dlabsos-text);
    }

    /* ---- Footer (status bar) ----
       Flex-child, BUKAN position:absolute seperti `.dlabsos-statusbar` lama — itulah
       sebabnya body menyusut dan baris terakhir konten tak lagi tertutup. Latarnya
       sengaja transparan (ikut lapisan glass `.dlabsos-window`, sama seperti
       titlebar) supaya tidak perlu di-override per plugin dan tetap ikut skin. */
    .dlabsos-window-footer {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: var(--dlabsos-space-2);
        flex: none;
        padding: 0.4rem 0.75rem;
        border-top: 1px solid var(--dlabsos-divider-solid);
        font-size: 0.72rem;
        color: var(--dlabsos-text);
    }

    .dlabsos-window-footer-side {
        display: flex;
        align-items: center;
        gap: var(--dlabsos-space-2);
        min-width: 0;
    }

    /* Gaya item sendiri ada di WindowFooterItems.svelte (scoped di sana).
       `state` mewarnai seluruh baris & menurun ke item — mewarisi semantik
       StatusBar lama. */
    .dlabsos-window-footer.is-done { color: var(--dlabsos-green); }
    .dlabsos-window-footer.is-failed { color: var(--dlabsos-danger); }
</style>
