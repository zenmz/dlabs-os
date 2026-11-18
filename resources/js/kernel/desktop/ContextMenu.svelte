<script>
    import { Menu } from '@dlabsos/ui';
    import { t } from '@dlabsos/i18n';
    import { placeAtPoint } from '../lib/placement.js';

    export let x = 0;
    export let y = 0;
    export let onClose = () => {};
    export let onOpenLaunchpad = () => {};
    export let onOpenTasks = () => {};
    export let onOpenP2pCa = () => {};
    export let onOpenSystemHealth = () => {};
    export let onChangeBackground = () => {};
    export let onChangeTheme = () => {};
    // onLock null = PIN belum aktif → item "Kunci" disembunyikan (tak ada gunanya
    // mengunci kalau belum ada PIN untuk membukanya).
    export let onLock = null;
    export let onLockSettings = () => {};
    export let onArrangeIcons = () => {};

    // Backdrop menangkap klik-luar → tutup; onSelect tiap item jalankan aksi lalu tutup.
    $: items = [
        { label: $t('desktopMenu.applications'), onSelect: () => { onOpenLaunchpad(); onClose(); } },
        { label: $t('desktopMenu.tasks'), onSelect: () => { onOpenTasks(); onClose(); } },
        { label: $t('desktopMenu.p2pCa'), onSelect: () => { onOpenP2pCa(); onClose(); } },
        { label: $t('desktopMenu.systemHealth'), onSelect: () => { onOpenSystemHealth(); onClose(); } },
        { label: $t('desktopMenu.background'), onSelect: () => { onChangeBackground(); onClose(); } },
        { label: $t('desktopMenu.theme'), onSelect: () => { onChangeTheme(); onClose(); } },
        { label: $t('desktopMenu.arrangeIcons'), onSelect: () => { onArrangeIcons(); onClose(); } },
        ...(onLock ? [{ label: $t('desktopMenu.lock'), onSelect: () => { onLock(); onClose(); } }] : []),
        { label: $t('desktopMenu.pinSettings'), onSelect: () => { onLockSettings(); onClose(); } },
    ];

    // Penempatan tepi layar. Menu dirender dulu di titik klik untuk DIUKUR
    // (`visibility:hidden`, jadi tak ada kedip), baru dipindah ke posisi yang
    // benar-benar muat. Tanpa ini, klik kanan dekat pojok kanan-bawah menaruh
    // hampir seluruh menu di luar viewport — terukur 130px ke kanan & 107px ke
    // bawah untuk menu 160×137.
    //
    // Ukuran dibaca via bind:clientWidth/clientHeight (bukan getBoundingClientRect
    // di onMount) supaya ikut menyesuaikan kalau daftar item berubah — item
    // "Kunci" muncul/hilang mengikuti status PIN.
    //
    // Yang diukur adalah pembungkus DALAM, bukan elemen yang diberi `max-height`.
    // Kalau yang diukur elemen yang sama, hasilnya umpan-balik: max-height
    // memotong tinggi → pengukuran mengecil → max-height dilepas → tinggi kembali
    // → berosilasi selamanya. Anak dari container ber-overflow tetap setinggi
    // aslinya, jadi pengukurannya stabil.
    let menuWidth = 0;
    let menuHeight = 0;
    let viewportW = typeof window !== 'undefined' ? window.innerWidth : 0;
    let viewportH = typeof window !== 'undefined' ? window.innerHeight : 0;

    $: placed = placeAtPoint({
        x,
        y,
        width: menuWidth,
        height: menuHeight,
        viewport: { w: viewportW, h: viewportH },
    });
    $: measured = menuWidth > 0 && menuHeight > 0;
</script>

<svelte:window bind:innerWidth={viewportW} bind:innerHeight={viewportH} />

<div class="context-menu-backdrop" role="presentation" on:pointerdown|self={onClose}>
    <div
        class="context-menu-anchor"
        style:left="{placed.x}px"
        style:top="{placed.y}px"
        style:visibility={measured ? '' : 'hidden'}
        style:max-height={placed.maxHeight ? `${placed.maxHeight}px` : ''}
        style:overflow-y={placed.maxHeight ? 'auto' : ''}
    >
        <div bind:clientWidth={menuWidth} bind:clientHeight={menuHeight}>
            <Menu {items} />
        </div>
    </div>
</div>

<style>
    .context-menu-backdrop {
        position: fixed;
        inset: 0;
        z-index: 1000;
    }

    /* Posisi menu dihitung placeAtPoint(); look panel + item dari atom .dlabsos-menu (@dlabsos/ui). */
    .context-menu-anchor {
        position: absolute;
    }
</style>
