<!--
  WelcomeWizard — first-run onboarding ala macOS Setup Assistant. Dua fase:
  (1) intro "Hello" — sapaan besar berganti bahasa dengan swoosh SVG yang
  digambar GSAP (efek tulisan tangan); (2) langkah setup (Nama → PIN → Tampilan)
  memakai komponen Wizard sebagai indikator. Tampil menggantikan desktop saat
  onboarding belum selesai (gerbang di Desktop.svelte). Warna lewat token
  --dlabsos-*, hormati tema light/dark.
-->
<script>
    import { onMount, onDestroy, tick } from 'svelte';
    import { get } from 'svelte/store';
    import { fly, fade } from 'svelte/transition';
    import { cubicOut } from 'svelte/easing';
    import { Button, Input, Field, Toggle, SegmentedControl, PinInput, Icon } from '@dlabsos/ui';
    import BrandBackdrop from '@dlabsos/shared/BrandBackdrop.svelte';
    import DlabsLogo from '@dlabsos/shared/DlabsLogo.svelte';
    import { t } from '@dlabsos/i18n';
    import { setTheme, theme, resolvedTheme } from './themeStore.js';
    import { completeOnboarding } from './onboardingStore.js';
    import { pinEnabled, pinLength, displayName as displayNameStore } from './lockStore.js';
    import { gsap, drawStroke, dur, ease } from '@dlabsos/shared/motion';

    const reduceMotion =
        typeof window !== 'undefined' && window.matchMedia('(prefers-reduced-motion: reduce)').matches;

    // --- Parallax mouse: latar (jauh) geser sedikit, konten (dekat) geser lebih.
    // Ease menuju target tiap frame supaya halus, bukan patah. Nonaktif kalau
    // user minta kurangi gerak.
    let bgX = 0, bgY = 0, contentX = 0, contentY = 0;
    let targetX = 0, targetY = 0;
    let parallaxRaf = 0;

    function onParallaxMove(event) {
        targetX = event.clientX / window.innerWidth - 0.5;
        targetY = event.clientY / window.innerHeight - 0.5;
    }

    function parallaxTick() {
        // Latar jauh: amplitudo kecil (±~5px). Konten dekat: lebih besar (±~13px),
        // dijaga kecil supaya geserannya tetap halus.
        bgX += (targetX * 10 - bgX) * 0.06;
        bgY += (targetY * 10 - bgY) * 0.06;
        contentX += (targetX * 26 - contentX) * 0.08;
        contentY += (targetY * 26 - contentY) * 0.08;
        parallaxRaf = requestAnimationFrame(parallaxTick);
    }

    // --- Simulasi tema: intro auto-cycle terang↔gelap tiap ~3.5s (showcase),
    // langsung set body[data-theme] TANPA persist. Transisi CSS (base backdrop,
    // logo, teks) bikin pergantian halus. Berhenti saat masuk langkah / unmount,
    // lalu kembalikan ke tema asli.
    let themeDemoTimer;
    let demoTheme;

    function startThemeDemo() {
        if (reduceMotion) return;
        demoTheme = get(resolvedTheme);
        themeDemoTimer = setInterval(() => {
            demoTheme = demoTheme === 'dark' ? 'light' : 'dark';
            document.body.dataset.theme = demoTheme;
        }, 3500);
    }

    function stopThemeDemo() {
        clearInterval(themeDemoTimer);
        themeDemoTimer = null;
        // Kembalikan ke tema asli (preferensi user), bukan sisa demo.
        document.body.dataset.theme = get(resolvedTheme);
    }

    // Sapaan multi-bahasa (macOS "Hello").
    const greetings = ['Halo', 'Hello', 'Bonjour', 'こんにちは', '안녕하세요', 'Hola', 'Ciao', 'Olá'];
    let greetingIndex = 0;
    let greetingTimer;
    let swooshPath;

    let phase = 'hello'; // 'hello' | 'steps'
    // Metadata langkah ala macOS Setup Assistant: ikon glyph + judul + deskripsi.
    $: STEPS = [
        { icon: 'user', title: $t('welcomeWizard.step1.title'), desc: $t('welcomeWizard.step1.desc') },
        { icon: 'lock', title: $t('welcomeWizard.step2.title'), desc: $t('welcomeWizard.step2.desc') },
        { icon: 'palette', title: $t('welcomeWizard.step3.title'), desc: $t('welcomeWizard.step3.desc') },
    ];
    let current = 0;
    let dir = 1; // arah transisi slide: 1 maju, -1 mundur
    let stepsEl; // root <form> langkah — dipakai untuk cari [data-autofocus]/tombol submit

    // Data form.
    let displayName = '';
    let workspaceName = '';
    let usePin = false;
    let pin = '';
    let themeChoice = $theme;
    let submitting = false;
    let error = '';

    $: themeOptions = [
        { value: 'light', label: $t('welcomeWizard.theme.light') },
        { value: 'dark', label: $t('welcomeWizard.theme.dark') },
        { value: 'auto', label: $t('welcomeWizard.theme.auto') },
    ];

    // Event `change` hanya dipancarkan saat user memilih (bukan mount) → preview
    // tema langsung, tanpa pola bind+reaktif yang ikut jalan saat inisialisasi.
    function pickTheme(event) {
        themeChoice = event.detail;
        setTheme(themeChoice);
    }

    function startSteps() {
        // Berhenti showcase tema begitu masuk pengaturan — langkah pakai tema asli
        // supaya user tenang mengisi (dan step "Tampilan" jadi pilihan sadar).
        stopThemeDemo();
        phase = 'steps';
    }

    function next() {
        if (current < STEPS.length - 1) { dir = 1; current += 1; }
    }

    function back() {
        if (current > 0) { dir = -1; current -= 1; }
    }

    // Transisi slide+fade antar langkah (arah mengikuti maju/mundur). Nonaktif
    // bila user minta kurangi gerak.
    function slideIn(node) {
        if (reduceMotion) return fade(node, { duration: 200 });
        return fly(node, { x: dir * 42, duration: 320, easing: cubicOut, opacity: 0 });
    }
    function slideOut(node) {
        if (reduceMotion) return fade(node, { duration: 150 });
        return fly(node, { x: dir * -42, duration: 240, easing: cubicOut, opacity: 0 });
    }

    // PIN wizard selalu tepat 6 digit (konsisten dengan copy "6 digit" &
    // LockSettingsDialog) — meski backend menerima 4..6.
    $: canFinish = !usePin || pin.length === 6;

    // WelcomeWizard bukan Modal kernel (full-screen sendiri, bukan lewat
    // ctx.ui.dialog) jadi tak kebagian autofocus/implicit-submission Modal
    // otomatis — direplikasi manual di sini dgn mekanisme SAMA
    // ([data-autofocus], fallback ke tombol submit pertama) biar konsisten.
    // Dipanggil tiap `current` berganti supaya Enter tetap bisa dipakai
    // berantai lintas langkah tanpa menyentuh mouse.
    async function focusStep() {
        await tick();
        if (!stepsEl) return;
        const explicit = stepsEl.querySelector('[data-autofocus]');
        const target = explicit ?? stepsEl.querySelector('button[type="submit"]:not([disabled])');
        target?.focus?.();
    }
    $: if (phase === 'steps') focusStep(current);

    // Satu <form> membungkus seluruh `.ww-steps` — submit menuju next()/finish()
    // sesuai langkah AKTIF saat ini, jadi Enter di langkah terakhir menyelesaikan
    // wizard (bukan "melompat" ke langkah yang tak ada).
    function onStepSubmit() {
        if (current < STEPS.length - 1) next();
        else finish();
    }

    async function finish() {
        if (submitting || !canFinish) return;
        submitting = true;
        error = '';
        try {
            await completeOnboarding({
                displayName: displayName.trim(),
                workspaceName: workspaceName.trim(),
                pin: usePin ? pin : null,
            });
            // Sinkronkan store lock supaya context menu & gerbang tahu PIN aktif.
            displayNameStore.set(displayName.trim());
            if (usePin) {
                pinEnabled.set(true);
                pinLength.set(pin.length);
            }
            // onboarded=true (di completeOnboarding) mengganti gerbang → desktop.
        } catch {
            error = $t('welcomeWizard.error.saveFailed');
            submitting = false;
        }
    }

    onMount(() => {
        greetingTimer = setInterval(() => {
            greetingIndex = (greetingIndex + 1) % greetings.length;
        }, 1400);
        if (swooshPath) drawStroke(swooshPath, { duration: dur.intro, ease: ease.inOut });

        if (!reduceMotion) {
            window.addEventListener('pointermove', onParallaxMove, { passive: true });
            parallaxRaf = requestAnimationFrame(parallaxTick);
        }
        startThemeDemo(); // showcase tema selama intro
    });

    onDestroy(() => {
        clearInterval(greetingTimer);
        stopThemeDemo();
        window.removeEventListener('pointermove', onParallaxMove);
        cancelAnimationFrame(parallaxRaf);
    });
</script>

<div class="ww" class:is-submitting={submitting}>
    <div class="ww-bg" style="transform: translate3d({bgX}px, {bgY}px, 0)">
        <BrandBackdrop />
    </div>

    {#if phase === 'steps' && current > 0}
        <button class="ww-back" type="button" on:click={back} in:fade={{ duration: 150 }}>
            <Icon name="chevron-left" size={18} /> {$t('welcomeWizard.back')}
        </button>
    {/if}

    <div class="ww-content" style="transform: translate3d({contentX}px, {contentY}px, 0)">
    {#if phase === 'hello'}
        <div class="ww-hello">
            <DlabsLogo height="2.6rem" />
            {#key greetingIndex}
                <div class="ww-greeting">{greetings[greetingIndex]}</div>
            {/key}
            <svg class="ww-swoosh" viewBox="0 0 320 40" fill="none" aria-hidden="true">
                <path
                    bind:this={swooshPath}
                    d="M8 26 C 60 6, 120 6, 170 22 S 280 34, 312 12"
                    stroke="var(--dlabsos-blue)"
                    stroke-width="3"
                    stroke-linecap="round"
                />
            </svg>
            <p class="ww-sub">{$t('welcomeWizard.hello.subtitle')}</p>
            <Button variant="primary" on:click={startSteps}>{$t('welcomeWizard.hello.start')}</Button>
        </div>
    {:else}
        <form class="ww-steps" bind:this={stepsEl} on:submit|preventDefault={onStepSubmit}>
            <div class="ww-stage">
                {#key current}
                    <div class="ww-step-pane" in:slideIn out:slideOut>
                        <div class="ww-step-icon">
                            <Icon name={STEPS[current].icon} size={34} strokeWidth={1.6} />
                        </div>
                        <h2 class="ww-title">{STEPS[current].title}</h2>
                        <p class="ww-hint">{STEPS[current].desc}</p>

                        <div class="ww-fields">
                            {#if current === 0}
                                <Field label={$t('welcomeWizard.step1.nameLabel')}>
                                    <Input bind:value={displayName} placeholder={$t('welcomeWizard.step1.namePlaceholder')} data-autofocus />
                                </Field>
                                <Field label={$t('welcomeWizard.step1.workspaceLabel')}>
                                    <Input bind:value={workspaceName} placeholder={$t('welcomeWizard.step1.workspacePlaceholder')} />
                                </Field>
                            {:else if current === 1}
                                <div class="ww-center">
                                    <Toggle bind:checked={usePin} label={$t('welcomeWizard.step2.pinToggle')} />
                                    {#if usePin}
                                        <!-- autofocus bawaan PinInput (bukan data-autofocus — toggle bukan
                                             target fokus yang baik, lihat exclusion checkbox/radio di Modal). -->
                                        <div class="ww-pin"><PinInput bind:value={pin} length={6} masked autofocus /></div>
                                    {/if}
                                </div>
                            {:else}
                                <div class="ww-center">
                                    <SegmentedControl options={themeOptions} value={themeChoice} on:change={pickTheme} />
                                </div>
                            {/if}
                        </div>
                    </div>
                {/key}
            </div>

            {#if error}
                <p class="dlabsos-modal-error">{error}</p>
            {/if}

            <div class="ww-cta">
                {#if current < STEPS.length - 1}
                    <Button variant="primary" type="submit">{$t('welcomeWizard.cta.next')}</Button>
                {:else}
                    <Button variant="primary" type="submit" loading={submitting} disabled={submitting || !canFinish}>{$t('welcomeWizard.cta.finish')}</Button>
                {/if}
            </div>
        </form>
    {/if}
    </div>
</div>

<style>
    .ww {
        position: fixed;
        inset: 0;
        z-index: 4000;
        overflow: hidden; /* lapisan parallax dibuat lebih besar dari viewport */
        display: flex;
        align-items: center;
        justify-content: center;
        /* Latar = BrandBackdrop (aurora brand) di belakang; .ww sendiri transparan. */
        color: var(--dlabsos-text);
        opacity: 1;
        transition: opacity 0.32s ease;
    }

    .ww.is-submitting {
        opacity: 0;
        pointer-events: none;
    }

    /* Lapisan latar parallax: dibuat lebih besar dari viewport (inset negatif)
       supaya geseran parallax tak pernah menyingkap tepi. */
    .ww-bg {
        position: absolute;
        inset: -32px;
        z-index: 0;
        will-change: transform;
    }

    /* Konten di atas aurora (lapisan "dekat" — geser lebih banyak dari latar). */
    .ww-content {
        position: relative;
        z-index: 1;
        width: 100%;
        display: flex;
        align-items: center;
        justify-content: center;
        will-change: transform;
    }

    /* Transisi warna halus saat tema berganti (dipakai showcase auto light/dark). */
    .ww-greeting,
    .ww-sub,
    .ww-title,
    .ww-hint {
        transition: color 0.9s ease;
    }

    /* --- Intro Hello --- */
    .ww-hello {
        display: flex;
        flex-direction: column;
        align-items: center;
        gap: var(--dlabsos-space-4);
        text-align: center;
    }

    .ww-greeting {
        font-size: var(--dlabsos-fs-display);
        font-weight: var(--dlabsos-fw-light);
        letter-spacing: -0.01em;
        animation: ww-fade 0.5s ease;
        margin-top: var(--dlabsos-space-2);
    }

    .ww-swoosh {
        width: 16rem;
        height: 2.4rem;
    }

    .ww-sub {
        margin: var(--dlabsos-space-2) 0 var(--dlabsos-space-4);
        color: var(--dlabsos-text-muted);
        font-size: var(--dlabsos-fs-lg);
    }

    @keyframes ww-fade {
        from { opacity: 0; transform: translateY(6px); }
        to { opacity: 1; transform: translateY(0); }
    }

    /* --- Langkah ala macOS Setup Assistant: full-screen, tanpa kartu/stepper,
       ikon glyph + judul + kolom terpusat, Continue di tengah bawah. --- */
    .ww-steps {
        /* .ww-steps kini <form> (implicit submission Enter) — nol-kan margin
           bawaan UA supaya tak menggeser posisi tengah, sama seperti Modal core. */
        margin: 0;
        width: 33rem;
        max-width: calc(100vw - 3rem);
        display: flex;
        flex-direction: column;
        align-items: center;
        gap: var(--dlabsos-space-6);
    }

    /* Panggung: tinggi tetap supaya CTA tak melompat saat pane in/out overlap
       (kedua pane absolut selama transisi slide). */
    .ww-stage {
        position: relative;
        width: 100%;
        min-height: 19rem;
    }

    .ww-step-pane {
        position: absolute;
        inset: 0;
        display: flex;
        flex-direction: column;
        align-items: center;
        text-align: center;
        gap: var(--dlabsos-space-4);
    }

    /* Ikon glyph brand di lingkaran lembut (SF-symbol-ish). */
    .ww-step-icon {
        width: 4.4rem;
        height: 4.4rem;
        border-radius: var(--dlabsos-radius-full);
        display: grid;
        place-items: center;
        color: var(--dlabsos-blue);
        background: rgb(var(--dlabsos-blue-rgb) / 0.12);
        transition: color 0.9s ease, background-color 0.9s ease;
    }

    .ww-title {
        margin: 0;
        font-size: var(--dlabsos-fs-3xl);
        font-weight: var(--dlabsos-fw-semibold);
        letter-spacing: -0.01em;
    }

    .ww-hint {
        margin: 0;
        max-width: 26rem;
        color: var(--dlabsos-text-muted);
        font-size: var(--dlabsos-fs-md);
        line-height: 1.5;
    }

    /* Kolom field terpusat; label tetap rata-kiri (macOS HIG). */
    .ww-fields {
        width: 100%;
        max-width: 24rem;
        display: flex;
        flex-direction: column;
        gap: var(--dlabsos-space-4);
        text-align: left;
        margin-top: var(--dlabsos-space-3);
    }

    .ww-center {
        display: flex;
        flex-direction: column;
        align-items: center;
        gap: var(--dlabsos-space-5);
    }

    .ww-pin {
        display: flex;
        justify-content: center;
    }

    .ww-cta {
        display: flex;
        justify-content: center;
    }

    /* Kembali: chevron halus pojok kiri-atas layar (di luar parallax). */
    .ww-back {
        position: absolute;
        top: 1.5rem;
        left: 1.5rem;
        z-index: 2;
        display: inline-flex;
        align-items: center;
        gap: 0.1rem;
        padding: 0.3rem 0.5rem 0.3rem 0.3rem;
        background: transparent;
        border: none;
        border-radius: var(--dlabsos-radius-md);
        color: var(--dlabsos-text-muted);
        font-size: var(--dlabsos-fs-md);
        cursor: pointer;
        transition: color 0.15s ease, background-color 0.15s ease;
    }

    .ww-back:hover {
        color: var(--dlabsos-text);
        background: var(--dlabsos-surface-hover);
    }
</style>
