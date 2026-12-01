<!--
  Right-click context menu for dock icons, macOS style (app checkmark, nubbin pointing at the icon).
  Wraps bits-ui `ContextMenu` directly: the dock-specific checked/nubbin needs don't belong in the shared dkit primitive.
  customAnchor via `[data-dock-slug]` (set by DockIcon.svelte) keeps the menu to the right of the ICON, not the click point.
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
    // DSystem offers no "Remove from Dock": it is the only entry to System Center from the rail (the server rejects it too).
    export let onRemoveFromDock = null;
    export let onAddToDesktop = null;

    // Exposed to the slot ({menuOpen}) so DockIcon can suppress its name tooltip while this menu is open.
    let menuOpen = false;

    // Nubbin geometry copied exactly from DockIcon.svelte (tooltip) so the proportions stay consistent.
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
        <!-- Keep preventScroll (true): bits-ui sets body pointer-events none while open, which locks the other dock icons on purpose. -->
        <ContextMenu.Content
            class="dockmenu-shell"
            customAnchor={`[data-dock-slug="${app.slug}"]`}
            side="right"
            align="center"
            sideOffset={12}
            onOpenAutoFocus={(e) => e.preventDefault()}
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
