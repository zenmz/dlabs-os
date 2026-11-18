<script>
    import { onMount, onDestroy } from 'svelte';
    import { background, DEFAULT_PHOTO_URL } from './backgroundStore.js';

    // Foto background: default gradient iridescent (tema AI/future), atau hasil
    // pilihan user lewat klik kanan → Ubah Background (persist di backgroundStore).
    $: photoUrl = $background?.full ?? DEFAULT_PHOTO_URL;
    $: credit = $background;

    let offsetX = 0;
    let offsetY = 0;
    let targetX = 0;
    let targetY = 0;
    let rafId = null;
    let reduceMotion = false;

    function handlePointerMove(event) {
        const relX = event.clientX / window.innerWidth - 0.5;
        const relY = event.clientY / window.innerHeight - 0.5;
        targetX = relX;
        targetY = relY;
        if (!rafId && !reduceMotion) {
            rafId = requestAnimationFrame(tick);
        }
    }

    function tick() {
        const dx = targetX - offsetX;
        const dy = targetY - offsetY;
        if (Math.abs(dx) < 0.001 && Math.abs(dy) < 0.001) {
            offsetX = targetX;
            offsetY = targetY;
            rafId = null;
            return;
        }
        // Ease toward target so movement feels fluid, not jumpy.
        offsetX += dx * 0.06;
        offsetY += dy * 0.06;
        rafId = requestAnimationFrame(tick);
    }

    onMount(() => {
        reduceMotion = window.matchMedia('(prefers-reduced-motion: reduce)').matches;

        if (!reduceMotion) {
            window.addEventListener('pointermove', handlePointerMove, { passive: true });
        }
    });

    onDestroy(() => {
        window.removeEventListener('pointermove', handlePointerMove);
        if (rafId) cancelAnimationFrame(rafId);
    });
</script>

<div class="desktop-background" class:is-static={reduceMotion} aria-hidden="true">
    <div
        class="desktop-parallax"
        style:transform={reduceMotion ? null : `translate3d(${(offsetX * 8).toFixed(2)}px, ${(offsetY * 8).toFixed(2)}px, 0)`}
    >
        <div
            class="desktop-photo"
            style:background-image="url('{photoUrl}')"
        ></div>
    </div>
</div>

{#if credit?.photographer}
    <a
        class="desktop-photo-credit"
        href={credit.photographer_url ?? '#'}
        target="_blank"
        rel="noopener noreferrer"
    >
        Foto oleh {credit.photographer} di Unsplash
    </a>
{/if}

<style>
    .desktop-background {
        position: fixed;
        inset: 0;
        overflow: hidden;
        z-index: 0;
        pointer-events: none;
        background: linear-gradient(180deg, #eef1fb 0%, #eaf2f4 100%);
    }

    /* Fallback gradient (dipakai kalau foto Unsplash gagal load, mis. offline)
       ikut gelap di dark mode — tanpa ini fallback-nya tetap terang meski
       seluruh chrome sudah gelap. */
    :global(body.desktop-body[data-theme='dark']) .desktop-background {
        background: linear-gradient(180deg, #0f1720 0%, #0a0e14 100%);
    }

    .desktop-parallax {
        position: absolute;
        inset: 0;
    }

    .desktop-photo {
        position: absolute;
        inset: -3%;
        background-size: cover;
        background-position: center;
        transform: scale(1.06);
    }

    .desktop-photo-credit {
        position: fixed;
        right: 0.75rem;
        bottom: 0.5rem;
        z-index: 1;
        font-size: 0.65rem;
        color: rgb(30 41 59 / 0.65);
        background: rgb(255 255 255 / 0.5);
        padding: 0.15rem 0.5rem;
        border-radius: var(--dlabsos-radius-full);
        text-decoration: none;
    }

    .desktop-photo-credit:hover {
        color: rgb(30 41 59 / 0.9);
    }

    :global(body.desktop-body[data-theme='dark']) .desktop-photo-credit {
        color: rgb(231 237 243 / 0.75);
        background: rgb(15 23 32 / 0.55);
    }

    :global(body.desktop-body[data-theme='dark']) .desktop-photo-credit:hover {
        color: rgb(231 237 243 / 1);
    }

    @media (prefers-reduced-motion: reduce) {
        .desktop-parallax,
        .desktop-photo {
            animation: none !important;
            transform: none !important;
        }
    }
</style>
