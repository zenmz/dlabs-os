<script>
    import { createEventDispatcher, onMount, tick } from 'svelte';
    import { fly, fade } from 'svelte/transition';
    import { cubicOut } from 'svelte/easing';
    import { Button, Icon } from '@dlabsos/ui';
    import BrandBackdrop from '@dlabsos/shared/BrandBackdrop.svelte';
    import DlabsLogo from '@dlabsos/shared/DlabsLogo.svelte';
    import { gsap } from '@dlabsos/shared/motion';
    import { t } from '@dlabsos/i18n';
    // Bundled through Vite: the core serves only public/build, so absolute /images paths would 404.
    import featureDesktop from '../../../assets/onboarding/feature-desktop.png';
    import featureAi from '../../../assets/onboarding/feature-ai.png';
    import featurePlugins from '../../../assets/onboarding/feature-plugins.png';
    import featureP2p from '../../../assets/onboarding/feature-p2p.png';

    export let initialPage = 0;

    const dispatch = createEventDispatcher();
    const reduceMotion =
        typeof window !== 'undefined' && window.matchMedia('(prefers-reduced-motion: reduce)').matches;

    let page = initialPage; // 0 = hero shelf, 1..4 = fullscreen object feature pages
    let dir = 1;
    let closing = false;
    let rootEl;

    // Page 1 refs
    let heroHeaderEl;
    let shelfEl;
    let slotEls = [];
    let heroCenterEl;
    let heroSheenEl;

    // Pages 2–5 refs
    let featureHeaderEl;
    let featureObjEl;
    let featureSheenEl;
    let featureChipsEl;
    let featureDescEl;
    let floatTween;

    // Multi-depth pointer parallax
    let bgX = 0;
    let bgY = 0;
    let objX = 0;
    let objY = 0;
    let fgX = 0;
    let fgY = 0;
    let tiltX = 0;
    let tiltY = 0;

    $: HERO_SLOTS = [
        { id: 'desktop', pageIndex: 1, image: featureDesktop, label: $t('welcomeWizard.showcase.desktop.eyebrow') },
        { id: 'ai', pageIndex: 2, image: featureAi, label: $t('welcomeWizard.showcase.ai.eyebrow') },
        { id: 'hero', pageIndex: 0, isHero: true, label: $t('welcomeWizard.showcase.hero.eyebrow') },
        { id: 'plugins', pageIndex: 3, image: featurePlugins, label: $t('welcomeWizard.showcase.plugins.eyebrow') },
        { id: 'p2p', pageIndex: 4, image: featureP2p, label: $t('welcomeWizard.showcase.p2p.eyebrow') },
    ];

    $: FEATURE_PAGES = [
        {
            id: 'desktop',
            image: featureDesktop,
            icon: 'app-window',
            eyebrow: $t('welcomeWizard.showcase.desktop.eyebrow'),
            title: $t('welcomeWizard.showcase.desktop.title'),
            desc: $t('welcomeWizard.showcase.desktop.desc'),
            chips: [
                { icon: 'layout-grid', label: $t('welcomeWizard.showcase.desktop.chip1') },
                { icon: 'layers', label: $t('welcomeWizard.showcase.desktop.chip2') },
                { icon: 'palette', label: $t('welcomeWizard.showcase.desktop.chip3') },
            ],
        },
        {
            id: 'ai',
            image: featureAi,
            icon: 'sparkles',
            eyebrow: $t('welcomeWizard.showcase.ai.eyebrow'),
            title: $t('welcomeWizard.showcase.ai.title'),
            desc: $t('welcomeWizard.showcase.ai.desc'),
            chips: [
                { icon: 'cpu', label: $t('welcomeWizard.showcase.ai.chip1') },
                { icon: 'zap', label: $t('welcomeWizard.showcase.ai.chip2') },
                { icon: 'message-square', label: $t('welcomeWizard.showcase.ai.chip3') },
            ],
        },
        {
            id: 'plugins',
            image: featurePlugins,
            icon: 'layout-grid',
            eyebrow: $t('welcomeWizard.showcase.plugins.eyebrow'),
            title: $t('welcomeWizard.showcase.plugins.title'),
            desc: $t('welcomeWizard.showcase.plugins.desc'),
            chips: [
                { icon: 'app-window', label: $t('welcomeWizard.showcase.plugins.chip1') },
                { icon: 'sliders-horizontal', label: $t('welcomeWizard.showcase.plugins.chip2') },
                { icon: 'circle-check', label: $t('welcomeWizard.showcase.plugins.chip3') },
            ],
        },
        {
            id: 'p2p',
            image: featureP2p,
            icon: 'shield-check',
            eyebrow: $t('welcomeWizard.showcase.p2p.eyebrow'),
            title: $t('welcomeWizard.showcase.p2p.title'),
            desc: $t('welcomeWizard.showcase.p2p.desc'),
            chips: [
                { icon: 'globe', label: $t('welcomeWizard.showcase.p2p.chip1') },
                { icon: 'key-round', label: $t('welcomeWizard.showcase.p2p.chip2') },
                { icon: 'lock', label: $t('welcomeWizard.showcase.p2p.chip3') },
            ],
        },
    ];

    const TOTAL_PAGES = 5;

    function heroSlotStyle(index) {
        const offset = index - 2;
        const abs = Math.abs(offset);
        const tx = offset === 0 ? 0 : offset * (abs === 1 ? 15.5 : 13.8);
        const scale = abs === 0 ? 1 : abs === 1 ? 0.66 : 0.44;
        const blur = abs >= 2 ? 2.5 : 0;
        const opacity = abs === 0 ? 1 : abs === 1 ? 0.96 : 0.72;
        const z = 5 - abs;
        return `transform: translate3d(${tx}rem, 0, 0) scale(${scale}); filter: blur(${blur}px); opacity: ${opacity}; z-index: ${z};`;
    }

    async function playHeroEntrance() {
        floatTween?.kill();
        if (reduceMotion) return;
        await tick();
        const tl = gsap.timeline();
        if (heroHeaderEl) {
            tl.from(heroHeaderEl, { y: -24, opacity: 0, duration: 0.55, ease: 'power3.out' }, 0);
        }
        if (shelfEl) {
            tl.from(shelfEl, { y: 48, opacity: 0, duration: 0.65, ease: 'power3.out' }, 0.05);
        }
        const slots = slotEls.filter(Boolean);
        if (slots.length) {
            tl.from(
                slots,
                { x: '+=240', opacity: 0, duration: 0.8, stagger: 0.07, ease: 'power3.out' },
                0.1,
            );
        }
        if (heroCenterEl) {
            tl.fromTo(
                heroCenterEl,
                { y: 0, scale: 0.92, rotate: -2.5 },
                { y: -26, scale: 1.09, rotate: 2, duration: 0.34, ease: 'power2.out' },
                0.68,
            ).to(
                heroCenterEl,
                { y: 0, scale: 1, rotate: 0, duration: 0.65, ease: 'elastic.out(1, 0.44)' },
                1.02,
            );
        }
        if (heroSheenEl) {
            tl.fromTo(
                heroSheenEl,
                { xPercent: -140, opacity: 0 },
                { xPercent: 180, opacity: 0.75, duration: 0.75, ease: 'power2.inOut' },
                0.85,
            );
        }
    }

    async function animateFeaturePage() {
        floatTween?.kill();
        if (reduceMotion) return;
        await tick();
        const tl = gsap.timeline();
        if (featureHeaderEl) {
            tl.fromTo(
                featureHeaderEl,
                { y: -18, opacity: 0 },
                { y: 0, opacity: 1, duration: 0.5, ease: 'power3.out' },
                0.05,
            );
        }
        if (featureObjEl) {
            tl.fromTo(
                featureObjEl,
                { scale: 0.82, y: 28, opacity: 0 },
                {
                    scale: 1,
                    y: 0,
                    opacity: 1,
                    duration: 0.7,
                    ease: 'back.out(1.45)',
                    onComplete: () => {
                        floatTween = gsap.to(featureObjEl, {
                            y: -10,
                            duration: 2.6,
                            ease: 'sine.inOut',
                            yoyo: true,
                            repeat: -1,
                        });
                    },
                },
                0.08,
            );
        }
        if (featureSheenEl) {
            tl.fromTo(
                featureSheenEl,
                { xPercent: -140, opacity: 0 },
                { xPercent: 180, opacity: 0.7, duration: 0.8, ease: 'power2.inOut' },
                0.28,
            );
        }
        if (featureChipsEl) {
            const chips = featureChipsEl.querySelectorAll('.ws-float-chip');
            if (chips.length) {
                tl.fromTo(
                    chips,
                    { y: 18, scale: 0.92, opacity: 0 },
                    { y: 0, scale: 1, opacity: 1, duration: 0.48, stagger: 0.08, ease: 'back.out(1.5)' },
                    0.22,
                );
            }
        }
        if (featureDescEl) {
            tl.fromTo(
                featureDescEl,
                { y: 14, opacity: 0 },
                { y: 0, opacity: 1, duration: 0.45, ease: 'power3.out' },
                0.25,
            );
        }
    }

    function goToPage(target) {
        if (target === page || target < 0 || target >= TOTAL_PAGES) return;
        dir = target > page ? 1 : -1;
        page = target;
        if (page === 0) playHeroEntrance();
        else animateFeaturePage();
    }

    function next() {
        if (page < TOTAL_PAGES - 1) goToPage(page + 1);
        else closeTour();
    }

    function prev() {
        if (page > 0) goToPage(page - 1);
    }

    function closeTour() {
        if (closing) return;
        closing = true;
        floatTween?.kill();
        if (reduceMotion || !rootEl) {
            dispatch('close');
            return;
        }
        gsap.to(rootEl, {
            opacity: 0,
            scale: 1.03,
            duration: 0.28,
            ease: 'power2.in',
            onComplete: () => dispatch('close'),
        });
    }

    function onPointerMove(event) {
        if (reduceMotion) return;
        const nx = event.clientX / window.innerWidth - 0.5;
        const ny = event.clientY / window.innerHeight - 0.5;
        bgX = nx * 14;
        bgY = ny * 14;
        objX = nx * 28;
        objY = ny * 22;
        fgX = nx * 46;
        fgY = ny * 34;
        tiltY = nx * 12;
        tiltX = -ny * 10;
    }

    function onKeydown(event) {
        if (event.key === 'ArrowRight') {
            event.preventDefault();
            next();
        } else if (event.key === 'ArrowLeft') {
            event.preventDefault();
            prev();
        } else if (event.key === 'Escape') {
            event.preventDefault();
            closeTour();
        }
    }

    function pageIn(node) {
        if (reduceMotion) return fade(node, { duration: 160 });
        return fly(node, { x: dir * 56, duration: 360, easing: cubicOut, opacity: 0 });
    }

    function pageOut(node) {
        if (reduceMotion) return fade(node, { duration: 120 });
        return fly(node, { x: dir * -56, duration: 240, easing: cubicOut, opacity: 0 });
    }

    onMount(() => {
        if (page === 0) playHeroEntrance();
        else animateFeaturePage();
    });
</script>

<svelte:window on:keydown={onKeydown} on:pointermove={onPointerMove} />

<div class="ws" bind:this={rootEl} in:fade={{ duration: reduceMotion ? 120 : 280 }}>
    <div class="ws-bg" style="transform: translate3d({bgX}px, {bgY}px, 0)">
        <BrandBackdrop />
    </div>

    <div class="ws-topbar">
        <Button variant="ghost" on:click={closeTour}>
            {$t('welcomeWizard.showcase.skip')}
        </Button>
    </div>

    <div class="ws-body">
        {#key page}
            <div class="ws-page" in:pageIn out:pageOut>
                {#if page === 0}
                    <header class="ws-header" bind:this={heroHeaderEl}>
                        <p class="ws-eyebrow">{$t('welcomeWizard.showcase.hero.eyebrow')}</p>
                        <h1 class="ws-title">{$t('welcomeWizard.showcase.hero.title')}</h1>
                    </header>

                    <div class="ws-hero-stage">
                        <div class="ws-shelf" bind:this={shelfEl} aria-hidden="true"></div>

                        <div class="ws-track">
                            {#each HERO_SLOTS as slot, i}
                                {@const isCenter = i === 2}
                                <button
                                    type="button"
                                    class="ws-slot"
                                    class:is-center={isCenter}
                                    style={heroSlotStyle(i)}
                                    bind:this={slotEls[i]}
                                    aria-label={slot.label}
                                    on:click={() => (isCenter ? next() : goToPage(slot.pageIndex))}
                                >
                                    {#if isCenter}
                                        <div
                                            class="ws-squircle-wrap"
                                            bind:this={heroCenterEl}
                                            style={!reduceMotion
                                                ? `transform: perspective(900px) rotateX(${tiltX}deg) rotateY(${tiltY}deg);`
                                                : ''}
                                        >
                                            <div class="ws-center-glow" aria-hidden="true"></div>
                                            <div class="ws-squircle is-hero">
                                                <div class="ws-hero-inner">
                                                    <DlabsLogo height="2.8rem" />
                                                </div>
                                                <span class="ws-sheen" bind:this={heroSheenEl} aria-hidden="true"></span>
                                            </div>
                                            <div class="ws-reflection" aria-hidden="true">
                                                <div class="ws-squircle is-hero">
                                                    <div class="ws-hero-inner">
                                                        <DlabsLogo height="2.8rem" />
                                                    </div>
                                                </div>
                                            </div>
                                        </div>
                                    {:else}
                                        <div class="ws-squircle-wrap">
                                            <div class="ws-squircle">
                                                <img src={slot.image} alt={slot.label} class="ws-img" draggable="false" />
                                            </div>
                                            <div class="ws-reflection" aria-hidden="true">
                                                <div class="ws-squircle">
                                                    <img src={slot.image} alt="" class="ws-img" draggable="false" />
                                                </div>
                                            </div>
                                        </div>
                                    {/if}
                                </button>
                            {/each}
                        </div>
                    </div>

                    <p class="ws-desc">{$t('welcomeWizard.showcase.hero.desc')}</p>
                {:else}
                    {@const feat = FEATURE_PAGES[page - 1]}
                    <header class="ws-header" bind:this={featureHeaderEl}>
                        <div class="ws-pill">
                            <Icon name={feat.icon} size={16} />
                            <span>{feat.eyebrow}</span>
                        </div>
                        <h1 class="ws-title">{feat.title}</h1>
                    </header>

                    <div class="ws-object-stage">
                        <div
                            class="ws-object-parallax"
                            style={!reduceMotion
                                ? `transform: translate3d(${objX}px, ${objY}px, 0);`
                                : ''}
                        >
                            <div
                                class="ws-object-wrap"
                                bind:this={featureObjEl}
                                style={!reduceMotion
                                    ? `transform: perspective(1000px) rotateX(${tiltX}deg) rotateY(${tiltY}deg);`
                                    : ''}
                            >
                                <div class="ws-object-glow" aria-hidden="true"></div>
                                <div class="ws-object-frame">
                                    <img src={feat.image} alt={feat.title} class="ws-img" draggable="false" />
                                    <span class="ws-sheen" bind:this={featureSheenEl} aria-hidden="true"></span>
                                </div>
                            </div>
                        </div>

                        <div
                            class="ws-float-chips"
                            bind:this={featureChipsEl}
                            style={!reduceMotion
                                ? `transform: translate3d(${fgX}px, ${fgY}px, 0);`
                                : ''}
                        >
                            {#each feat.chips as chip}
                                <span class="ws-float-chip">
                                    <Icon name={chip.icon} size={16} />
                                    <span>{chip.label}</span>
                                </span>
                            {/each}
                        </div>
                    </div>

                    <p class="ws-desc" bind:this={featureDescEl}>{feat.desc}</p>
                {/if}
            </div>
        {/key}

        {#if page > 0}
            <button
                type="button"
                class="ws-edge-btn ws-edge-left"
                aria-label={$t('welcomeWizard.back')}
                on:click={prev}
                transition:fade={{ duration: 150 }}
            >
                <Icon name="chevron-left" size={22} />
            </button>
        {/if}

        <button
            type="button"
            class="ws-edge-btn ws-edge-right"
            aria-label={page < TOTAL_PAGES - 1 ? $t('welcomeWizard.cta.next') : $t('welcomeWizard.showcase.enter')}
            on:click={next}
        >
            <Icon name="chevron-right" size={22} />
        </button>
    </div>

    <footer class="ws-footer">
        <div class="ws-dots" role="tablist" aria-label={$t('welcomeWizard.showcase.slidesLabel')}>
            {#each Array(TOTAL_PAGES) as _, i}
                <button
                    type="button"
                    role="tab"
                    aria-selected={i === page}
                    aria-label={i === 0 ? $t('welcomeWizard.showcase.hero.eyebrow') : FEATURE_PAGES[i - 1].title}
                    class="ws-dot"
                    class:is-active={i === page}
                    on:click={() => goToPage(i)}
                ></button>
            {/each}
        </div>

        {#if page === TOTAL_PAGES - 1}
            <div in:fade={{ duration: 180 }}>
                <Button variant="primary" on:click={closeTour}>
                    {$t('welcomeWizard.showcase.enter')}
                </Button>
            </div>
        {/if}
    </footer>
</div>

<style>
    .ws {
        position: fixed;
        inset: 0;
        z-index: 3500;
        overflow: hidden;
        display: flex;
        flex-direction: column;
        align-items: center;
        color: var(--dlabsos-text);
    }

    .ws-bg {
        position: absolute;
        inset: -24px;
        z-index: 0;
        transition: transform 0.25s ease-out;
        will-change: transform;
    }

    .ws-topbar {
        position: relative;
        z-index: 4;
        width: 100%;
        display: flex;
        justify-content: flex-end;
        padding: var(--dlabsos-space-4) var(--dlabsos-space-5) 0;
    }

    .ws-body {
        position: relative;
        z-index: 2;
        width: 100%;
        flex: 1;
    }

    .ws-page {
        position: absolute;
        inset: 0;
        display: flex;
        flex-direction: column;
        align-items: center;
        justify-content: space-between;
    }

    /* --- Shared presentation typography --- */
    .ws-header {
        position: relative;
        z-index: 3;
        text-align: center;
        padding: 0 var(--dlabsos-space-6);
        display: flex;
        flex-direction: column;
        align-items: center;
        gap: 0.6rem;
    }

    .ws-eyebrow {
        margin: 0;
        font-size: clamp(1rem, 1.3vw, 1.2rem);
        font-weight: var(--dlabsos-fw-semibold);
        color: var(--dlabsos-text);
        opacity: 0.85;
    }

    .ws-pill {
        display: inline-flex;
        align-items: center;
        gap: 0.5rem;
        padding: 0.4rem 0.95rem;
        border-radius: var(--dlabsos-radius-full);
        background: var(--dlabsos-glass-bg);
        -webkit-backdrop-filter: var(--dlabsos-glass-filter);
        backdrop-filter: var(--dlabsos-glass-filter);
        border: 1px solid var(--dlabsos-glass-border);
        box-shadow: var(--dlabsos-glass-shadow);
        color: var(--dlabsos-blue);
        font-size: var(--dlabsos-fs-sm);
        font-weight: var(--dlabsos-fw-semibold);
        letter-spacing: 0.02em;
    }

    .ws-title {
        margin: 0;
        font-size: clamp(2.15rem, 4.4vw, 3.5rem);
        font-weight: var(--dlabsos-fw-bold);
        letter-spacing: -0.03em;
        line-height: 1.12;
        max-width: 54rem;
    }

    .ws-desc {
        position: relative;
        z-index: 3;
        margin: var(--dlabsos-space-2) 0 0;
        max-width: 44rem;
        padding: 0 var(--dlabsos-space-6);
        text-align: center;
        font-size: clamp(1.05rem, 1.45vw, 1.3rem);
        line-height: 1.55;
        color: var(--dlabsos-text-muted);
    }

    /* --- Page 1: Hero 5-slot squircle shelf --- */
    .ws-hero-stage {
        position: relative;
        width: 100%;
        flex: 1;
        min-height: 21rem;
        display: flex;
        align-items: center;
        justify-content: center;
    }

    .ws-shelf {
        position: absolute;
        left: 0;
        right: 0;
        bottom: 0;
        height: 42%;
        background: linear-gradient(
            180deg,
            rgb(255 255 255 / 0.36) 0%,
            rgb(255 255 255 / 0.72) 100%
        );
        -webkit-backdrop-filter: blur(22px) saturate(180%);
        backdrop-filter: blur(22px) saturate(180%);
        border-top: 1px solid rgb(255 255 255 / 0.65);
        z-index: 1;
    }

    :global(body[data-theme='dark']) .ws-shelf {
        background: linear-gradient(
            180deg,
            rgb(20 27 37 / 0.45) 0%,
            rgb(12 17 24 / 0.82) 100%
        );
        border-top-color: rgb(255 255 255 / 0.14);
    }

    .ws-track {
        position: relative;
        z-index: 2;
        width: 100%;
        height: 18rem;
        display: flex;
        align-items: center;
        justify-content: center;
        margin-top: -1.5rem;
    }

    .ws-slot {
        position: absolute;
        padding: 0;
        border: none;
        background: transparent;
        cursor: pointer;
    }

    .ws-squircle-wrap {
        position: relative;
        display: flex;
        flex-direction: column;
        align-items: center;
        transition: transform 0.2s ease-out;
        will-change: transform;
    }

    .ws-center-glow {
        position: absolute;
        inset: -1.25rem;
        border-radius: 28%;
        background: radial-gradient(
            circle,
            rgb(var(--dlabsos-blue-rgb) / 0.28) 0%,
            rgb(var(--dlabsos-green-rgb) / 0.14) 45%,
            transparent 72%
        );
        filter: blur(18px);
        z-index: -1;
    }

    .ws-squircle {
        position: relative;
        width: 14.5rem;
        height: 14.5rem;
        border-radius: 22.5%;
        overflow: hidden;
        border: 1px solid var(--dlabsos-glass-border);
        box-shadow:
            0 18px 40px rgb(0 0 0 / 0.16),
            0 2px 6px rgb(0 0 0 / 0.08);
        background: var(--dlabsos-surface-strong);
        display: grid;
        place-items: center;
    }

    .ws-squircle.is-hero {
        background: linear-gradient(
            145deg,
            rgb(var(--dlabsos-blue-rgb) / 0.18) 0%,
            rgb(var(--dlabsos-green-rgb) / 0.16) 100%
        );
        -webkit-backdrop-filter: var(--dlabsos-glass-filter);
        backdrop-filter: var(--dlabsos-glass-filter);
    }

    .ws-hero-inner {
        width: 100%;
        height: 100%;
        display: grid;
        place-items: center;
        background: radial-gradient(circle at 30% 25%, rgb(255 255 255 / 0.65), transparent 65%);
    }

    :global(body[data-theme='dark']) .ws-hero-inner {
        background: radial-gradient(circle at 30% 25%, rgb(255 255 255 / 0.12), transparent 65%);
    }

    .ws-reflection {
        position: absolute;
        top: calc(100% + 0.35rem);
        left: 0;
        right: 0;
        transform: scaleY(-1);
        pointer-events: none;
        opacity: 0.42;
        filter: blur(1.5px);
        -webkit-mask-image: linear-gradient(to bottom, transparent 38%, rgb(0 0 0 / 0.9) 100%);
        mask-image: linear-gradient(to bottom, transparent 38%, rgb(0 0 0 / 0.9) 100%);
    }

    /* --- Pages 2–5: Huge floating parallax object (no card) --- */
    .ws-object-stage {
        position: relative;
        width: 100%;
        flex: 1;
        display: flex;
        flex-direction: column;
        align-items: center;
        justify-content: center;
        gap: var(--dlabsos-space-5);
        padding: var(--dlabsos-space-2) var(--dlabsos-space-5);
    }

    .ws-object-parallax {
        transition: transform 0.22s ease-out;
        will-change: transform;
    }

    .ws-object-wrap {
        position: relative;
        transition: transform 0.22s ease-out;
        will-change: transform;
    }

    .ws-object-glow {
        position: absolute;
        inset: -2.5rem;
        border-radius: 30%;
        background: radial-gradient(
            circle,
            rgb(var(--dlabsos-blue-rgb) / 0.32) 0%,
            rgb(var(--dlabsos-green-rgb) / 0.18) 45%,
            transparent 72%
        );
        filter: blur(36px);
        z-index: -1;
    }

    .ws-object-frame {
        position: relative;
        width: clamp(16rem, 36vh, 24.5rem);
        height: clamp(16rem, 36vh, 24.5rem);
        border-radius: 22.5%;
        overflow: hidden;
        border: 1.5px solid var(--dlabsos-glass-border);
        box-shadow:
            0 28px 64px rgb(0 0 0 / 0.22),
            0 6px 18px rgb(0 0 0 / 0.1);
        background: var(--dlabsos-surface-soft);
    }

    .ws-float-chips {
        display: flex;
        flex-wrap: wrap;
        justify-content: center;
        gap: var(--dlabsos-space-3);
        transition: transform 0.25s ease-out;
        will-change: transform;
    }

    .ws-float-chip {
        display: inline-flex;
        align-items: center;
        gap: 0.5rem;
        padding: 0.55rem 1.1rem;
        border-radius: var(--dlabsos-radius-full);
        background: var(--dlabsos-glass-bg);
        -webkit-backdrop-filter: var(--dlabsos-glass-filter);
        backdrop-filter: var(--dlabsos-glass-filter);
        border: 1px solid var(--dlabsos-glass-border);
        box-shadow: var(--dlabsos-glass-shadow);
        font-size: var(--dlabsos-fs-sm);
        font-weight: var(--dlabsos-fw-medium);
        color: var(--dlabsos-text);
    }

    .ws-sheen {
        position: absolute;
        inset: -20%;
        width: 45%;
        background: linear-gradient(
            105deg,
            transparent 0%,
            rgb(255 255 255 / 0.45) 50%,
            transparent 100%
        );
        transform: skewX(-22deg);
        opacity: 0;
        pointer-events: none;
    }

    .ws-img {
        width: 100%;
        height: 100%;
        object-fit: cover;
        display: block;
    }

    /* --- Shared edge chevrons & footer --- */
    .ws-edge-btn {
        position: absolute;
        top: 50%;
        transform: translateY(-50%);
        z-index: 4;
        width: 2.6rem;
        height: 4.2rem;
        display: grid;
        place-items: center;
        border-radius: var(--dlabsos-radius-md);
        background: var(--dlabsos-glass-bg);
        -webkit-backdrop-filter: var(--dlabsos-glass-filter);
        backdrop-filter: var(--dlabsos-glass-filter);
        border: 1px solid var(--dlabsos-glass-border);
        box-shadow: var(--dlabsos-glass-shadow);
        color: var(--dlabsos-text);
        cursor: pointer;
        transition: background-color 0.18s ease, transform 0.18s ease;
    }

    .ws-edge-btn:hover {
        background: var(--dlabsos-glass-bg-focus);
        transform: translateY(-50%) scale(1.04);
    }

    .ws-edge-left { left: var(--dlabsos-space-4); }
    .ws-edge-right { right: var(--dlabsos-space-4); }

    .ws-footer {
        position: relative;
        z-index: 3;
        width: 100%;
        padding: var(--dlabsos-space-3) var(--dlabsos-space-5) var(--dlabsos-space-5);
        display: flex;
        align-items: center;
        justify-content: center;
        gap: var(--dlabsos-space-4);
        min-height: 3.5rem;
    }

    .ws-dots {
        display: flex;
        align-items: center;
        gap: 0.45rem;
    }

    .ws-dot {
        width: 0.5rem;
        height: 0.5rem;
        padding: 0;
        border: none;
        border-radius: var(--dlabsos-radius-full);
        background: var(--dlabsos-fill-secondary);
        cursor: pointer;
        transition: width 0.25s ease, background-color 0.25s ease;
    }

    .ws-dot.is-active {
        width: 1.5rem;
        background: var(--dlabsos-blue);
    }

    @media (max-width: 760px) {
        .ws-squircle {
            width: 10.5rem;
            height: 10.5rem;
        }
        .ws-object-frame {
            width: 14rem;
            height: 14rem;
        }
    }

    @media (prefers-reduced-transparency: reduce) {
        .ws-shelf,
        .ws-edge-btn,
        .ws-pill,
        .ws-float-chip,
        .ws-squircle.is-hero {
            background: var(--dlabsos-surface-strong);
            -webkit-backdrop-filter: none;
            backdrop-filter: none;
        }
    }
</style>
