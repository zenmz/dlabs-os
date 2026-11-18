<!--
  Carousel — geser antar slide, di atas embla-carousel-svelte (gesture + snap).
  Membungkus atom .dlabsos-carousel*. slides = array; render tiap slide via slot
  `slide` (let:slide let:index). Tombol prev/next + dots. @dlabsos/ui.
-->
<script>
    import { t as tr } from '../../../lib/i18n/index.js';
    import emblaCarouselSvelte from 'embla-carousel-svelte';
    import ChevronLeft from '@lucide/svelte/icons/chevron-left';
    import ChevronRight from '@lucide/svelte/icons/chevron-right';

    export let slides = [];
    export let options = { loop: false };

    let api;
    let selected = 0;
    let snaps = [];
    let canPrev = false;
    let canNext = false;

    function onInit(e) {
        api = e.detail;
        snaps = api.scrollSnapList();
        api.on('select', sync);
        api.on('reInit', () => {
            snaps = api.scrollSnapList();
            sync();
        });
        sync();
    }
    function sync() {
        if (!api) return;
        selected = api.selectedScrollSnap();
        canPrev = api.canScrollPrev();
        canNext = api.canScrollNext();
    }
</script>

<div class="dlabsos-carousel">
    <div class="dlabsos-carousel-viewport" use:emblaCarouselSvelte={{ options }} on:emblaInit={onInit}>
        <div class="dlabsos-carousel-track">
            {#each slides as slide, i}
                <div class="dlabsos-carousel-slide">
                    <slot name="slide" {slide} index={i}>{slide}</slot>
                </div>
            {/each}
        </div>
    </div>

    <button class="dlabsos-carousel-btn is-prev" type="button" aria-label={$tr('ui.carousel.prev')} disabled={!canPrev} on:click={() => api?.scrollPrev()}>
        <ChevronLeft size={16} strokeWidth={2} />
    </button>
    <button class="dlabsos-carousel-btn is-next" type="button" aria-label={$tr('ui.carousel.next')} disabled={!canNext} on:click={() => api?.scrollNext()}>
        <ChevronRight size={16} strokeWidth={2} />
    </button>

    {#if snaps.length > 1}
        <div class="dlabsos-carousel-dots">
            {#each snaps as _, i}
                <button class="dlabsos-carousel-dot" class:is-active={selected === i} type="button" aria-label={`Slide ${i + 1}`} on:click={() => api?.scrollTo(i)}></button>
            {/each}
        </div>
    {/if}
</div>

<style>
    @layer dlabsos.components {
        /* Carousel (embla). */
        .dlabsos-carousel { position: relative; }
        .dlabsos-carousel-viewport { overflow: hidden; border-radius: var(--dlabsos-radius-md); }
        .dlabsos-carousel-track { display: flex; }
        .dlabsos-carousel-slide { flex: 0 0 100%; min-width: 0; }
        .dlabsos-carousel-btn {
            position: absolute;
            top: 50%;
            transform: translateY(-50%);
            display: inline-flex;
            align-items: center;
            justify-content: center;
            width: 1.9rem;
            height: 1.9rem;
            border-radius: var(--dlabsos-radius-full);
            border: 1px solid var(--dlabsos-panel-border);
            background: var(--dlabsos-panel-bg);
            color: var(--dlabsos-text);
            cursor: pointer;
            box-shadow: var(--dlabsos-shadow-sm);
        }
        .dlabsos-carousel-btn:disabled { opacity: 0.4; cursor: not-allowed; }
        .dlabsos-carousel-btn.is-prev { left: 0.4rem; }
        .dlabsos-carousel-btn.is-next { right: 0.4rem; }
        .dlabsos-carousel-dots { display: flex; justify-content: center; gap: 0.35rem; margin-top: var(--dlabsos-space-3); }
        .dlabsos-carousel-dot {
            width: 0.5rem; height: 0.5rem; border-radius: var(--dlabsos-radius-full);
            border: none; background: var(--dlabsos-panel-border); cursor: pointer; padding: 0;
        }
        .dlabsos-carousel-dot.is-active { background: var(--dlabsos-blue); }
    }
</style>
