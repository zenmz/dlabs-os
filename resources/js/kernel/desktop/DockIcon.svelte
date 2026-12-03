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
    // Passed from DockContextMenu (bind:open): gates the tooltip because bits-ui forces pointer-events:auto on the trigger while the menu is open, so mouseleave never fires and the tooltip would stack over the menu.
    export let menuOpen = false;
    // 'active' | 'background' | 'minimized' | null, from appDockState()
    export let state = null;

    $: IconComponent = resolveIcon(icon);

    // Tooltip tail geometry (px, root font-size 16px): R = corner radius, TAIL_W = half the tail opening height on the left of the body, TAIL_LEN = how far the tail protrudes left.
    // The body is shifted right by TAIL_LEN (padding-left) so the whole shape fits its own box, since clip-path cannot paint outside it.
    const R = 8;
    const TAIL_W = 6;
    const TAIL_LEN = 8;

    let width = 0;
    let height = 0;

    // Body starts at x = TAIL_LEN, tail tip at x = 0; cubic curves join tail and body smoothly like the macOS dock tooltip.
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

    // Tooltip is portaled to <body> (bits-ui, anchored via [data-dock-slug]) so overflow-x:hidden on .desktop-dock-item does not clip it; open/close follows icon hover and `dragging` forces close. Shell styles live in resources/css/app.css (.docktip-*).
    let hovered = false;
    // Reset hovered while this icon's menu is open so the tooltip does not stick after close (mouseleave may not fire while body pointer-events:none).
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
    <button class="desktop-dock-icon" on:click={onClick} aria-label={name}>
        <svelte:component this={IconComponent} size={glyphSize} strokeWidth={1.75} />
    </button>
    {#if state}
        <span class="desktop-dock-dot" aria-hidden="true"></span>
    {/if}
</div>

{#if slug}
    <!-- disableHoverableContent: open follows the icon hover only, so the content must be pointer-events:none or bits-ui's inline pointer-events:auto would catch the pointer and override .docktip-shell. -->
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
        /* no backdrop-filter: dozens of small blurs over the parallax background make window scroll raster late */
        box-shadow: var(--dlabsos-liquid-shine), 0 8px 20px -8px rgb(30 41 59 / 0.35);
        color: var(--dlabsos-text);
        cursor: pointer;
        transition: transform 150ms ease, box-shadow 150ms ease, background 150ms ease;
    }

    .desktop-dock-icon:hover {
        transform: translateX(6px) scale(1.06);
        box-shadow: var(--dlabsos-liquid-shine), 0 10px 26px -8px rgb(30 41 59 / 0.45);
    }

    /* Edge-side bar: the dock hugs the left edge, so the running indicator sits left of the icon */
    .desktop-dock-dot {
        position: absolute;
        left: -0.42rem;
        top: 50%;
        width: 3px;
        height: 12px;
        margin-top: -6px;
        border-radius: 2px;
        background: var(--dlabsos-blue);
        pointer-events: none;
    }

    /* While drag-reordering the icon lifts and the tooltip hides (`dragging` → tipOpen=false) so it does not cover icons sliding into place. */
    .desktop-dock-item.is-dragging .desktop-dock-icon {
        cursor: grabbing;
        transform: scale(1.1);
        box-shadow: 0 14px 32px -8px rgb(30 41 59 / 0.55);
        transition: none;
    }
</style>
