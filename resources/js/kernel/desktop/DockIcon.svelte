<script>
    import { resolveIcon } from '../components/icons.js';
    import { Tooltip } from 'bits-ui';

    export let icon;
    export let name;
    export let onClick;
    export let slug = null;
    export let onPointerDown = null;
    export let dragging = false;
    export let glyphSize = 22;
    // Diteruskan dari DockContextMenu (bind:open): true saat context menu ikon
    // INI sedang terbuka. Wajib jadi gate tooltip — untuk ikon yg menunya
    // terbuka, bits-ui memaksa pointer-events:auto pada trigger-nya sehingga
    // mouseleave TIDAK terkirim (hovered tetap true); tanpa gate ini tooltip
    // ikut tampil menumpuk di atas context menu-nya sendiri.
    export let menuOpen = false;

    $: IconComponent = resolveIcon(icon);

    // Geometri moncong tooltip (px, root font-size 16px):
    // R        = radius sudut kotak tooltip
    // TAIL_W   = setengah tinggi bukaan moncong di sisi kiri body
    // TAIL_LEN = seberapa jauh ujung moncong menonjol ke kiri
    // Body tooltip digeser ke kanan sejauh TAIL_LEN (lewat padding-left) supaya
    // seluruh shape (body + moncong) muat dalam bounding box element sendiri —
    // clip-path tidak bisa melukis di luar box, jadi box-nya harus cukup lebar.
    const R = 8;
    const TAIL_W = 6;
    const TAIL_LEN = 8;

    let width = 0;
    let height = 0;

    // Body dimulai di x = TAIL_LEN, ujung moncong di x = 0.
    // Sambungan moncong↔body pakai kurva kubik (bukan garis lurus/sudut tajam)
    // supaya menyatu halus, persis referensi tooltip dock macOS.
    $: bodyLeft = TAIL_LEN;
    $: cy = height / 2;
    $: clipPath = width > 0 && height > 0
        ? `path('M ${bodyLeft + R} 0` +
          ` H ${width - R} Q ${width} 0 ${width} ${R}` +
          ` V ${height - R} Q ${width} ${height} ${width - R} ${height}` +
          ` H ${bodyLeft + R} Q ${bodyLeft} ${height} ${bodyLeft} ${height - R}` +
          ` L ${bodyLeft} ${cy + TAIL_W}` +
          ` C ${bodyLeft - TAIL_LEN * 0.2} ${cy + TAIL_W * 0.55} 0 ${cy + TAIL_W * 0.35} 0 ${cy}` +
          ` C 0 ${cy - TAIL_W * 0.35} ${bodyLeft - TAIL_LEN * 0.2} ${cy - TAIL_W * 0.55} ${bodyLeft} ${cy - TAIL_W}` +
          ` L ${bodyLeft} ${R} Q ${bodyLeft} 0 ${bodyLeft + R} 0 Z')`
        : 'none';

    // Tooltip di-portal ke <body> (bits-ui, anchor ke ikon lewat [data-dock-slug])
    // supaya TIDAK kepotong overflow dock saat mode scroll (posisi absolute di
    // dalam .desktop-dock-item kena clip overflow-x:hidden).
    // Buka/tutup dikendalikan dari hover ikon; `dragging` memaksa tutup. Anchor &
    // style shell/badan tooltip global ada di resources/css/app.css (.docktip-*).
    let hovered = false;
    // Saat menu ikon ini terbuka, reset hovered supaya begitu menu ditutup
    // tooltip tak "nyangkut" muncul (mouseleave mungkin tak terkirim selagi
    // body pointer-events:none) — tunggu gerak mouse berikutnya.
    $: if (menuOpen) hovered = false;
    $: tipOpen = hovered && !dragging && !menuOpen && !!slug;
</script>

<div
    class="desktop-dock-item"
    class:is-dragging={dragging}
    data-dock-slug={slug}
    on:pointerdown={onPointerDown}
    on:mouseenter={() => (hovered = true)}
    on:mouseleave={() => (hovered = false)}
>
    <button class="desktop-dock-icon" on:click={onClick}>
        <svelte:component this={IconComponent} size={glyphSize} strokeWidth={1.75} />
    </button>
</div>

{#if slug}
    <!-- disableHoverableContent: open dikendalikan PENUH dari hover ikon (bukan
         hover konten), jadi konten tooltip harus benar-benar pointer-events:none
         — tanpa ini bits-ui memasang pointer-events:auto inline pada konten
         (hoverable) yang bisa menangkap pointer & menimpa .docktip-shell. -->
    <Tooltip.Provider disableHoverableContent>
        <Tooltip.Root open={tipOpen}>
            <Tooltip.Portal>
                <Tooltip.Content
                    class="docktip-shell"
                    customAnchor={`[data-dock-slug="${slug}"]`}
                    side="right"
                    align="center"
                    sideOffset={12}
                >
                    <span
                        class="docktip"
                        bind:clientWidth={width}
                        bind:clientHeight={height}
                        style:clip-path={clipPath}
                        style:-webkit-clip-path={clipPath}
                        style:visibility={width > 0 ? '' : 'hidden'}
                    >{name}</span>
                </Tooltip.Content>
            </Tooltip.Portal>
        </Tooltip.Root>
    </Tooltip.Provider>
{/if}

<style>
    .desktop-dock-item {
        position: relative;
        display: flex;
        align-items: center;
    }

    .desktop-dock-icon {
        display: flex;
        align-items: center;
        justify-content: center;
        width: var(--dock-icon-size, 3rem);
        height: var(--dock-icon-size, 3rem);
        border-radius: var(--dlabsos-radius-lg);
        border: 1px solid var(--dlabsos-surface-border);
        background: var(--dlabsos-surface-soft);
        /* tanpa backdrop-filter: puluhan blur kecil di atas background parallax membuat raster scroll window telat */
        box-shadow: 0 8px 20px -8px rgb(30 41 59 / 0.35);
        color: var(--dlabsos-text);
        cursor: pointer;
        transition: transform 150ms ease, box-shadow 150ms ease;
    }

    .desktop-dock-icon:hover {
        transform: translateX(6px) scale(1.06);
        box-shadow: 0 10px 26px -8px rgb(30 41 59 / 0.45);
    }

    /* Selagi di-drag reorder — icon terangkat & tooltip disembunyikan (lewat
       state `dragging` → tipOpen=false) supaya tidak menutupi ikon lain yang
       sedang slide ke slot barunya. */
    .desktop-dock-item.is-dragging .desktop-dock-icon {
        cursor: grabbing;
        transform: scale(1.1);
        box-shadow: 0 14px 32px -8px rgb(30 41 59 / 0.55);
        transition: none;
    }
</style>
