<!--
  Sidebar — kolom navigasi kiri (pola macOS Settings / dwebenv WorkspaceSwitcher).
  Bagian dari design system bawaan @dlabsos/ui. Style di app.css (.dlabsos-sidebar*)
  supaya satu sumber kebenaran & bisa dipakai lintas plugin/widget tanpa copy CSS.

  Lebarnya bisa diseret (standar, `resizable` default true). Isi `key` dengan slug
  plugin supaya lebar hasil seret tersimpan server-side (Setting sidebar_widths);
  tanpa `key` komponen tetap bisa diseret tapi lebarnya tidak persist — jadi
  @dlabsos/ui tetap bisa dipakai di luar konteks desktop (mis. katalog dkit).
  Double-click pegangan = balik ke lebar default.

  Komponen ini merender DUA root: <aside> + pegangan seret di sebelahnya, mengikuti
  pola DWebEnv (pegangan sebagai flex-sibling, bukan anak <aside>) — kalau pegangan
  ditaruh di dalam <aside> yang `overflow-y: auto`, ia ikut menggulung bersama isi.
-->
<script>
    import { t as tr } from '../../../lib/i18n/index.js';
    import { onMount } from 'svelte';
    import { getSidebarWidth, loadSidebarWidths, resetSidebarWidth, saveSidebarWidth } from '../../../lib/sidebarWidth.js';

    // BREAKING (chrome window native): prop `title` DIHAPUS. Judul app sudah
    // tertulis di titlebar window, jadi mengulangnya di puncak sidebar cuma
    // memakan baris — sidebar langsung mulai dari menunya.
    export let key = '';
    export let resizable = true;
    export let min = 160;
    export let max = 520;

    // null = pakai lebar default dari app.css (belum pernah diseret/tersimpan).
    let width = null;

    onMount(async () => {
        if (!key) return;
        await loadSidebarWidths();
        width = getSidebarWidth(key);
    });

    function onDown(event) {
        event.preventDefault();
        const startX = event.clientX;
        // Lebar terukur, bukan `width` — kalau belum pernah diseret nilainya null
        // dan drag harus tetap mulai dari lebar default yang sedang tampil.
        const startWidth = event.currentTarget.previousElementSibling?.getBoundingClientRect().width ?? min;

        function onMove(e) {
            width = Math.min(max, Math.max(min, Math.round(startWidth + (e.clientX - startX))));
        }

        function onUp() {
            window.removeEventListener('pointermove', onMove);
            // Persist di titik commit saja, bukan tiap pointermove.
            if (key && width !== null) saveSidebarWidth(key, width);
        }

        window.addEventListener('pointermove', onMove);
        window.addEventListener('pointerup', onUp, { once: true });
    }

    function onReset() {
        width = null;
        if (key) resetSidebarWidth(key);
    }
</script>

<aside class="dlabsos-sidebar" style={width === null ? null : `width:${width}px`}>
    <slot />
</aside>
{#if resizable}
    <div
        class="dlabsos-sidebar-resizer"
        role="separator"
        aria-orientation="vertical"
        aria-label={$tr('ui.sidebar.resize')}
        on:pointerdown={onDown}
        on:dblclick={onReset}
    ></div>
{/if}
