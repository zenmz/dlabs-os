<!--
  Rating — input bintang. Membungkus atom .dlabsos-rating*. bind:value (0..max).
  `readonly` menonaktifkan interaksi (tampil-saja). Emit 'change'. @dlabsos/ui.
-->
<script>
    import { createEventDispatcher } from 'svelte';
    import Star from '@lucide/svelte/icons/star';

    export let value = 0;
    export let max = 5;
    export let readonly = false;
    export let size = 18;

    const dispatch = createEventDispatcher();
    function pick(n) {
        if (readonly) return;
        value = n;
        dispatch('change', n);
    }
</script>

<div class="dlabsos-rating" class:is-readonly={readonly} role="slider" aria-valuenow={value} aria-valuemin="0" aria-valuemax={max}>
    {#each Array(max) as _, i}
        <button
            class="dlabsos-rating-star"
            class:is-on={i < value}
            type="button"
            aria-label={`${i + 1} dari ${max}`}
            on:click={() => pick(i + 1)}
        >
            <Star {size} strokeWidth={1.8} fill={i < value ? 'currentColor' : 'none'} />
        </button>
    {/each}
</div>

<style>
    @layer dlabsos.components {
    .dlabsos-rating { display: inline-flex; gap: 0.15rem; }
    .dlabsos-rating-star {
        border: none; background: transparent; padding: 0; cursor: pointer;
        color: var(--dlabsos-status-muted); display: inline-flex;
    }
    .dlabsos-rating-star.is-on { color: var(--dlabsos-warn); }
    .dlabsos-rating.is-readonly .dlabsos-rating-star { cursor: default; }
    }
</style>
