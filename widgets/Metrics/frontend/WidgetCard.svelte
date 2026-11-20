<script>
    export let onClick = null;
    // genie-effect fallback target for windows opened from this card that have no dock icon
    export let sourceId = null;

    function onKeydown(e) {
        if (onClick && (e.key === 'Enter' || e.key === ' ')) onClick();
    }
</script>

<div
    class="widget-card"
    class:is-clickable={!!onClick}
    role={onClick ? 'button' : null}
    tabindex={onClick ? 0 : null}
    data-window-source={sourceId}
    on:click={onClick}
    on:keydown={onKeydown}
>
    <slot />
</div>

<style>
    .widget-card {
        position: relative;
        /* fills the grid-slot exactly; flex column lets children push their last element down with margin-top:auto */
        width: 100%;
        height: 100%;
        box-sizing: border-box;
        display: flex;
        flex-direction: column;
        padding: 1.1rem 1.15rem 1rem;
        border-radius: 1.1rem;
        border: 1px solid var(--dlabsos-surface-border);
        background: var(--dlabsos-surface-soft);
        overflow: hidden;
        transform: perspective(700px) rotateX(0deg) rotateY(0deg) translateY(0) scale(1);
        transform-origin: center bottom;
        transition: transform 320ms cubic-bezier(0.16, 1, 0.3, 1);
        backdrop-filter: blur(4px) saturate(180%);
        box-shadow: 0 8px 20px -8px rgb(30 41 59 / 0.35);
        /* own GPU layer so hover start/stop does not re-promote it every frame */
        will-change: transform;
        /* pointer on every card, clickable or not, to match the hover effects */
        cursor: pointer;
    }

    /* separate element animating opacity: transitioning box-shadow directly repaints every frame and stutters with 3D transform + backdrop-filter */
    .widget-card::after {
        content: '';
        position: absolute;
        inset: 0;
        border-radius: inherit;
        box-shadow: 0 20px 36px -12px rgb(30 41 59 / 0.5);
        opacity: 0;
        transition: opacity 320ms cubic-bezier(0.16, 1, 0.3, 1);
        pointer-events: none;
    }

    /* glass sheen sweeping left to right on hover */
    .widget-card::before {
        content: '';
        position: absolute;
        inset: 0;
        background: linear-gradient(
            115deg,
            transparent 0%,
            transparent 38%,
            rgb(255 255 255 / 0.65) 50%,
            transparent 62%,
            transparent 100%
        );
        transform: translateX(-130%);
        transition: transform 650ms ease;
        will-change: transform;
        pointer-events: none;
    }

    .widget-card:hover {
        transform: perspective(700px) rotateX(4deg) rotateY(-3deg) translateY(-5px) scale(1.015);
    }

    .widget-card:hover::after {
        opacity: 1;
    }

    .widget-card:hover::before {
        transform: translateX(130%);
    }
</style>
