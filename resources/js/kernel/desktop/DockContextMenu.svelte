<!--
  Context menu klik-kanan icon dock, gaya macOS (checkmark app, nubbin menunjuk
  ke icon). Dibungkus langsung di atas bits-ui `ContextMenu` (bukan lewat wrapper
  dkit feedback/ContextMenu.svelte — kontraknya terlalu sederhana untuk
  checked/nubbin dock ini, dan kebutuhan ini spesifik untuk 1 use-case sehingga
  tidak dibebankan ke primitive dkit umum yang dipakai banyak plugin lain).

  customAnchor via selector `[data-dock-slug]` (dipasang DockIcon.svelte) supaya
  menu selalu nongol di kanan ICON, bukan mengikuti titik klik seperti context
  menu native.
-->
<script>
    import { ContextMenu } from 'bits-ui';
    import { t } from '@dlabsos/i18n';
    import Check from '@lucide/svelte/icons/check';
    import SquarePlus from '@lucide/svelte/icons/square-plus';
    import MonitorDown from '@lucide/svelte/icons/monitor-down';
    import PinOff from '@lucide/svelte/icons/pin-off';
    import { openWindow, focusAllWindowsForApp, hideAllWindowsForApp, closeAllWindowsForApp } from './windowStore.js';

    export let app;
    // DSystem tak menawarkan "Cabut dari Dock" — ia satu-satunya pintu masuk
    // Pusat Sistem dari rail. Server menolaknya juga (DockOrder::PINNED_SLUGS).
    export let onRemoveFromDock = null;
    export let onAddToDesktop = null;

    // Diekspos ke slot ({menuOpen}) supaya DockIcon bisa men-suppress tooltip
    // nama app selagi menu ikon ini terbuka — trigger tetap pointer-events:auto
    // untuk ikon aktif, jadi mouseleave tak terkirim & tooltip akan menumpuk di
    // atas menu kalau tidak digate eksplisit.
    let menuOpen = false;

    // Geometri moncong — copy PERSIS dari DockIcon.svelte (tooltip nama app),
    // bukan derivasi baru: constant (R/TAIL_W/TAIL_LEN) dan formula clip-path
    // sama persis, supaya proporsi nubbin menu ini konsisten dgn nubbin tooltip
    // yg sudah dianggap pas. Tinggi box beda jauh dari tooltip, tapi nubbin
    // sengaja tetap sama kecilnya — bukan ukuran box yg menentukan besar nubbin.
    const R = 8;
    const TAIL_W = 6;
    const TAIL_LEN = 8;

    let menuW = 0;
    let menuH = 0;

    $: bodyLeft = TAIL_LEN;
    $: cy = menuH / 2;
    $: clipPath = menuW > 0 && menuH > 0
        ? `path('M ${bodyLeft + R} 0` +
          ` H ${menuW - R} Q ${menuW} 0 ${menuW} ${R}` +
          ` V ${menuH - R} Q ${menuW} ${menuH} ${menuW - R} ${menuH}` +
          ` H ${bodyLeft + R} Q ${bodyLeft} ${menuH} ${bodyLeft} ${menuH - R}` +
          ` L ${bodyLeft} ${cy + TAIL_W}` +
          ` C ${bodyLeft - TAIL_LEN * 0.2} ${cy + TAIL_W * 0.55} 0 ${cy + TAIL_W * 0.35} 0 ${cy}` +
          ` C 0 ${cy - TAIL_W * 0.35} ${bodyLeft - TAIL_LEN * 0.2} ${cy - TAIL_W * 0.55} ${bodyLeft} ${cy - TAIL_W}` +
          ` L ${bodyLeft} ${R} Q ${bodyLeft} 0 ${bodyLeft + R} 0 Z')`
        : 'none';

    function openNewInstance() {
        openWindow({
            pluginSlug: app.slug,
            title: app.name,
            width: app.width,
            height: app.height,
            instanceKey: `menu-${Date.now()}`,
        });
    }
</script>

<ContextMenu.Root bind:open={menuOpen}>
    <ContextMenu.Trigger class="dockmenu-trigger">
        <slot {menuOpen} />
    </ContextMenu.Trigger>
    <ContextMenu.Portal>
        <!-- preventScroll default (true) SENGAJA dipertahankan — bits-ui memasang
             `document.body.style.pointerEvents = 'none'` global selagi menu terbuka, yg justru
             DIINGINKAN di sini: icon dock lain harus terkunci (tak bisa di-hover/tooltip/membesar)
             selama menu terbuka. Icon yg lagi dibuka menunya sendiri tetap "membesar" via CSS
             `[data-state='open']` (app.css), bukan lewat :hover asli — jadi tak bergantung
             pointer-events sama sekali. -->
        <ContextMenu.Content
            class="dockmenu-shell"
            customAnchor={`[data-dock-slug="${app.slug}"]`}
            side="right"
            align="center"
            sideOffset={12}
        >
            <div class="dockmenu-wrap">
                <div
                    class="dockmenu-backdrop dockmenu-visual"
                    aria-hidden="true"
                    style:clip-path={clipPath}
                    style:-webkit-clip-path={clipPath}
                ></div>
                <div
                    class="dockmenu-items dockmenu-arrow-left"
                    bind:clientWidth={menuW}
                    bind:clientHeight={menuH}
                >
                    <div class="dockmenu-item is-header is-checked">
                        <Check size={14} strokeWidth={2} />
                        <span>{app.name}</span>
                    </div>
                    <ContextMenu.Separator class="dockmenu-sep" />
                    <ContextMenu.Item class="dockmenu-item" onSelect={openNewInstance}>
                        <SquarePlus size={14} strokeWidth={1.8} />
                        <span>{$t('dockMenu.newWindow')}</span>
                    </ContextMenu.Item>
                    <ContextMenu.Separator class="dockmenu-sep" />
                    <ContextMenu.Item class="dockmenu-item" onSelect={() => focusAllWindowsForApp(app.slug)}>
                        {$t('dockMenu.showAll')}
                    </ContextMenu.Item>
                    <ContextMenu.Item class="dockmenu-item" onSelect={() => hideAllWindowsForApp(app.slug)}>
                        {$t('dockMenu.hide')}
                    </ContextMenu.Item>
                    <ContextMenu.Item class="dockmenu-item is-danger" onSelect={() => closeAllWindowsForApp(app.slug)}>
                        {$t('dockMenu.quit')}
                    </ContextMenu.Item>
                    {#if onAddToDesktop || onRemoveFromDock}
                        <ContextMenu.Separator class="dockmenu-sep" />
                    {/if}
                    {#if onAddToDesktop}
                        <ContextMenu.Item class="dockmenu-item" onSelect={() => onAddToDesktop(app)}>
                            <MonitorDown size={14} strokeWidth={1.8} />
                            <span>{$t('launchpad.menu.addToDesktop')}</span>
                        </ContextMenu.Item>
                    {/if}
                    {#if onRemoveFromDock}
                        <ContextMenu.Item class="dockmenu-item" onSelect={() => onRemoveFromDock(app)}>
                            <PinOff size={14} strokeWidth={1.8} />
                            <span>{$t('launchpad.menu.unpinDock')}</span>
                        </ContextMenu.Item>
                    {/if}
                </div>
            </div>
        </ContextMenu.Content>
    </ContextMenu.Portal>
</ContextMenu.Root>
