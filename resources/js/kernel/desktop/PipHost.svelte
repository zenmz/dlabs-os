<script>
    // PipHost — desktop-level presenter for floating PiP (see pipStore.js). Core owns chrome (default position,
    // drag, hide button); plugins only supply `component`+`props` (mirrors DialogHost). The ✕ only HIDES the PiP,
    // it does not end its content (e.g. a call keeps running).
    import { Icon } from '@dlabsos/ui';
    import { t } from '@dlabsos/i18n';
    import { pips, pipFor } from './pipStore.js';
    import { clampToBounds } from '../lib/placement.js';

    let positions = {}; // windowId -> {x, y}, default bottom-right, stacked
    let drag = null; // {windowId, startX, startY, origX, origY}

    // PiP box size: width fixed by CSS (.dlabsos-pip{width:240px}), height depends on plugin content; 160 is a good-enough estimate (also used by defaultPos).
    const PIP_W = 240;
    const PIP_H = 160;

    function defaultPos(n) {
        return { x: window.innerWidth - PIP_W - 16, y: window.innerHeight - PIP_H - 16 - n * 24 };
    }

    function fit(pos) {
        return clampToBounds({
            ...pos,
            width: PIP_W,
            height: PIP_H,
            bounds: { w: window.innerWidth, h: window.innerHeight },
        });
    }

    // PiP is `position:fixed` and defaults to bottom-right — a shrunk window would leave it off-screen with no
    // way back (its hide button too), so positions are re-clamped on every viewport change.
    function refit() {
        const next = {};
        for (const [id, pos] of Object.entries(positions)) next[id] = fit(pos);
        positions = next;
    }

    // Sync `positions` with the active `$pips` on every list change — full REASSIGN (nested mutation via a function
    // call in the template is not tracked by legacy Svelte) and drops entries of vanished PiPs (stacking offset would drift).
    $: {
        const next = {};
        $pips.forEach((p, i) => { next[p.windowId] = positions[p.windowId] ?? defaultPos(i); });
        positions = next;
    }

    function startDrag(e, windowId) {
        const pos = positions[windowId];
        drag = { windowId, startX: e.clientX, startY: e.clientY, origX: pos.x, origY: pos.y };
        window.addEventListener('pointermove', onDrag);
        window.addEventListener('pointerup', stopDrag);
    }
    function onDrag(e) {
        if (!drag) return;
        positions = {
            ...positions,
            [drag.windowId]: fit({
                x: drag.origX + (e.clientX - drag.startX),
                y: drag.origY + (e.clientY - drag.startY),
            }),
        };
    }
    function stopDrag() {
        drag = null;
        window.removeEventListener('pointermove', onDrag);
        window.removeEventListener('pointerup', stopDrag);
    }
</script>

<svelte:window on:resize={refit} />

{#each $pips as entry (entry.windowId)}
    {@const pos = positions[entry.windowId]}
    {#if pos}
    <div class="dlabsos-pip" style="left:{pos.x}px; top:{pos.y}px;">
        <div class="dlabsos-pip-grip" on:pointerdown={(e) => startDrag(e, entry.windowId)}>
            <Icon name="grip-horizontal" size={12} />
            <!-- Pure hide, does NOT end content (a call keeps running). No re-summon except refocusing the window then blurring again — known limit, see createViewStore in the DChat plugin's view.svelte.js. -->
            <button
                class="dlabsos-pip-close"
                type="button"
                title={$t('dockMenu.hide')}
                aria-label={$t('dockMenu.hide')}
                on:click={() => pipFor(entry.windowId).hide()}
            >
                <Icon name="x" size={12} />
            </button>
        </div>
        <div class="dlabsos-pip-body">
            <svelte:component this={entry.component} {...entry.props} />
        </div>
    </div>
    {/if}
{/each}

<style>
    .dlabsos-pip {
        position: fixed;
        z-index: 800;
        width: 240px;
        border-radius: var(--dlabsos-radius-lg, 10px);
        overflow: hidden;
        box-shadow: 0 8px 28px rgb(0 0 0 / 0.35);
        background: var(--dlabsos-surface, #1c1c1e);
    }
    .dlabsos-pip-grip {
        display: flex;
        align-items: center;
        justify-content: space-between;
        padding: 0.2rem 0.35rem;
        cursor: grab;
        touch-action: none;
        color: var(--dlabsos-text-muted);
        background: rgb(0 0 0 / 0.25);
    }
    .dlabsos-pip-grip:active { cursor: grabbing; }
    .dlabsos-pip-close {
        display: inline-flex;
        align-items: center;
        justify-content: center;
        border: none;
        background: transparent;
        color: inherit;
        padding: 0.1rem;
        cursor: pointer;
        border-radius: var(--dlabsos-radius-full, 999px);
    }
    .dlabsos-pip-close:hover { background: rgb(255 255 255 / 0.12); }
    .dlabsos-pip-body { display: block; }
</style>
