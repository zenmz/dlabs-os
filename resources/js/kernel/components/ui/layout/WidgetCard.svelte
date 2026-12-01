<!-- WidgetCard: glass card that fills a desktop widget grid slot (rail/overlay), with tilt + sheen hover. `onClick` makes it a button; `sourceId` sets data-window-source so a window opened from the card (with no dock icon) genie-shrinks back to it. Flex column: a last child with margin-top:auto sticks to the bottom. @dlabsos/ui. -->
<script>
    export let onClick = null;
    export let sourceId = null;
    export let label = undefined;

    function onKeydown(e) {
        if (onClick && (e.key === 'Enter' || e.key === ' ')) {
            e.preventDefault();
            onClick(e);
        }
    }
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
<div
    class="dlabsos-widget-card"
    class:is-clickable={!!onClick}
    role={onClick ? 'button' : null}
    tabindex={onClick ? 0 : null}
    aria-label={label}
    data-window-source={sourceId}
    on:click={onClick}
    on:keydown={onKeydown}
>
    <slot />
</div>

<style>
    @layer dlabsos.components {
    .dlabsos-widget-card {
        position: relative;
        width: 100%;
        height: 100%;
        box-sizing: border-box;
        display: flex;
        flex-direction: column;
        padding: var(--dlabsos-space-4);
        border-radius: var(--dlabsos-radius-xl);
        border: 1px solid var(--dlabsos-surface-border);
        background: var(--dlabsos-liquid-tint);
        overflow: hidden;
        container-type: size;
        transform: perspective(1200px) rotateX(0deg) rotateY(0deg) translateY(0) scale(1);
        transform-origin: center center;
        transition: transform 550ms cubic-bezier(0.25, 0.8, 0.25, 1);
        -webkit-backdrop-filter: var(--dlabsos-liquid-blur);
        backdrop-filter: var(--dlabsos-liquid-blur);
        box-shadow: var(--dlabsos-liquid-shine), var(--dlabsos-liquid-shadow);
        /* own GPU layer so hover start/stop does not re-promote it every frame */
        will-change: transform;
    }

    .dlabsos-widget-card.is-clickable { cursor: pointer; }
    .dlabsos-widget-card:focus-visible { outline: 2px solid var(--dlabsos-blue); outline-offset: 2px; }

    /* shadow on a separate layer animating opacity: transitioning box-shadow itself repaints every frame under 3D transform + backdrop-filter */
    .dlabsos-widget-card::after {
        content: '';
        position: absolute;
        inset: 0;
        border-radius: inherit;
        box-shadow: 0 20px 36px -12px rgb(30 41 59 / 0.5);
        opacity: 0;
        transition: opacity 550ms cubic-bezier(0.25, 0.8, 0.25, 1);
        pointer-events: none;
    }

    .dlabsos-widget-card::before {
        content: '';
        position: absolute;
        inset: 0;
        background: linear-gradient(115deg, transparent 0%, transparent 38%, rgb(255 255 255 / 0.65) 50%, transparent 62%, transparent 100%);
        transform: translateX(-130%);
        transition: transform 1100ms cubic-bezier(0.45, 0, 0.25, 1);
        will-change: transform;
        pointer-events: none;
    }

    /* a gentle lift: a stronger tilt on a large card reads as wobble */
    .dlabsos-widget-card:hover { transform: perspective(1200px) rotateX(3.2deg) rotateY(-2.3deg) translateY(-4px) scale(1.012); }
    .dlabsos-widget-card:hover::after { opacity: 1; }
    .dlabsos-widget-card:hover::before { transform: translateX(130%); }

    @media (prefers-reduced-transparency: reduce) {
        .dlabsos-widget-card {
            background: var(--dlabsos-surface-strong);
            -webkit-backdrop-filter: none;
            backdrop-filter: none;
        }
    }

    @media (prefers-reduced-motion: reduce) {
        .dlabsos-widget-card, .dlabsos-widget-card::before, .dlabsos-widget-card::after { transition: none; }
        .dlabsos-widget-card:hover { transform: none; }
    }
    }
</style>
