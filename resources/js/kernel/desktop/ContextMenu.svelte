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
    // onLock null = PIN not active yet → the "Lock" item is hidden.
    export let onLock = null;
    export let onLockSettings = () => {};
    export let onArrangeIcons = () => {};
    // [{ key, label }] of widgets the user hid; each gets its own "show" item.
    export let hiddenWidgets = [];
    export let onShowWidget = () => {};
    // Stacked rails offer "Tidy" (back to the spaced default), otherwise "Stack"; the two alternate.
    export let widgetsStacked = false;
    export let onStackWidgets = () => {};
    export let onTidyWidgets = () => {};

    $: items = [
        { label: $t('desktopMenu.applications'), onSelect: () => { onOpenLaunchpad(); onClose(); } },
        { label: $t('desktopMenu.tasks'), onSelect: () => { onOpenTasks(); onClose(); } },
        { label: $t('desktopMenu.p2pCa'), onSelect: () => { onOpenP2pCa(); onClose(); } },
        { label: $t('desktopMenu.systemHealth'), onSelect: () => { onOpenSystemHealth(); onClose(); } },
        { label: $t('desktopMenu.background'), onSelect: () => { onChangeBackground(); onClose(); } },
        { label: $t('desktopMenu.theme'), onSelect: () => { onChangeTheme(); onClose(); } },
        { label: $t('desktopMenu.arrangeIcons'), onSelect: () => { onArrangeIcons(); onClose(); } },
        widgetsStacked
            ? { label: $t('desktopMenu.tidyWidgets'), onSelect: () => { onTidyWidgets(); onClose(); } }
            : { label: $t('desktopMenu.stackWidgets'), onSelect: () => { onStackWidgets(); onClose(); } },
        ...hiddenWidgets.map((w) => ({
            label: $t('desktopMenu.showWidget', { name: w.label }),
            onSelect: () => { onShowWidget(w.key); onClose(); },
        })),
        ...(onLock ? [{ label: $t('desktopMenu.lock'), onSelect: () => { onLock(); onClose(); } }] : []),
        { label: $t('desktopMenu.pinSettings'), onSelect: () => { onLockSettings(); onClose(); } },
    ];

    // Screen-edge placement: the menu first renders at the click point to be MEASURED (`visibility:hidden`, no flicker), then moves to a position that fits.
    // Size comes from bind:clientWidth/clientHeight so it follows item list changes ("Lock" appears/disappears with PIN state).
    // Measure the INNER wrapper, not the element with `max-height`: measuring the same element makes max-height and the measurement feed back and oscillate forever.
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

    /* Menu position is computed by placeAtPoint(); panel look + items come from the .dlabsos-menu atom (@dlabsos/ui). */
    .context-menu-anchor {
        position: absolute;
    }
</style>
