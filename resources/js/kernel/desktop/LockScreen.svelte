<!-- LockScreen: full-screen macOS-style lock; the desktop behind is not booted while locked. A privacy gate, not real auth (see App\Services\LockService). -->
<script>
    import { onMount, onDestroy, tick } from 'svelte';
    import { t, fmt } from '@dlabsos/i18n';
    import { PinInput, Avatar } from '@dlabsos/ui';
    import { background, DEFAULT_PHOTO_URL } from './backgroundStore.js';
    import { pinLength, displayName, unlock, verifyPin } from './lockStore.js';
    import { shake } from '@dlabsos/shared/motion';

    let pin = '';
    let error = '';
    let verifying = false;
    let unlocking = false;
    let authEl;
    let pinComponent;

    $: wallpaper = $background?.full ?? DEFAULT_PHOTO_URL;
    $: name = $displayName || 'DLabsOS';

    // Clock refreshed every 30s (enough for minute display).
    let now = new Date();
    let clockTimer;
    $: timeStr = $fmt.time(now, { timeStyle: undefined, hour: '2-digit', minute: '2-digit', hour12: false });
    $: dateStr = $fmt.date(now, { weekday: 'long', day: 'numeric', month: 'long' });

    async function attempt(value) {
        if (verifying || unlocking) return;
        verifying = true;
        error = '';
        const { ok, throttled, offline } = await verifyPin(value);
        verifying = false;

        if (ok) {
            unlocking = true;
            await tick();
            // Brief fade before the desktop boots (macOS blur-to-clear).
            setTimeout(unlock, 320);
            return;
        }

        error = throttled
            ? $t('lock.error.throttled')
            : offline
                ? $t('lock.error.offline')
                : $t('lock.error.wrongPin');
        pin = '';
        if (authEl) shake(authEl);
        // Refocus the first box so the user can retype right after a wrong PIN.
        pinComponent?.focus();
    }

    function onComplete(event) {
        attempt(event.detail);
    }

    onMount(() => {
        clockTimer = setInterval(() => (now = new Date()), 30000);
    });

    onDestroy(() => clearInterval(clockTimer));
</script>

<div class="lock-screen" class:is-unlocking={unlocking}>
    <div class="lock-wallpaper" style="background-image: url('{wallpaper}');" aria-hidden="true"></div>
    <div class="lock-scrim" aria-hidden="true"></div>

    <div class="lock-clock">
        <div class="lock-date">{dateStr}</div>
        <div class="lock-time">{timeStr}</div>
    </div>

    <div class="lock-auth" bind:this={authEl}>
        <Avatar {name} size={72} />
        <div class="lock-name">{name}</div>

        <div class="lock-pin">
            <PinInput
                bind:this={pinComponent}
                bind:value={pin}
                length={$pinLength}
                size="sm"
                masked
                disabled={unlocking}
                invalid={!!error}
                autofocus
                on:complete={onComplete}
            />
        </div>

        {#if error}
            <div class="lock-error" role="alert">{error}</div>
        {:else}
            <div class="lock-hint">{$t('lock.hint')}</div>
        {/if}
    </div>
</div>

<style>
    .lock-screen {
        position: fixed;
        inset: 0;
        z-index: 4000;
        display: flex;
        flex-direction: column;
        align-items: center;
        color: #fff;
        opacity: 1;
        transition: opacity 0.32s ease;
    }

    .lock-screen.is-unlocking {
        opacity: 0;
        pointer-events: none;
    }

    .lock-wallpaper {
        position: absolute;
        inset: -4%;
        background-size: cover;
        background-position: center;
        filter: blur(18px) saturate(140%) brightness(0.72);
        transform: scale(1.08);
    }

    /* Thin dark scrim keeps white text and PIN contrasty over any wallpaper. */
    .lock-scrim {
        position: absolute;
        inset: 0;
        background: linear-gradient(180deg, rgb(15 23 42 / 0.35) 0%, rgb(15 23 42 / 0.15) 40%, rgb(15 23 42 / 0.5) 100%);
    }

    .lock-clock {
        position: relative;
        margin-top: 9vh;
        text-align: center;
        text-shadow: 0 2px 20px rgb(0 0 0 / 0.35);
    }

    .lock-date {
        font-size: var(--dlabsos-fs-2xl);
        font-weight: var(--dlabsos-fw-medium);
        opacity: 0.92;
    }

    /* Huge clock, viewport-scaled and clamped. */
    .lock-time {
        font-size: clamp(5rem, 11vw, 8.5rem);
        font-weight: var(--dlabsos-fw-light);
        line-height: 1.02;
        letter-spacing: -0.02em;
    }

    /* Compact auth block bottom-center; the middle stays open. */
    .lock-auth {
        position: relative;
        margin-top: auto;
        margin-bottom: 10vh;
        display: flex;
        flex-direction: column;
        align-items: center;
        gap: var(--dlabsos-space-4);
    }

    .lock-name {
        font-size: var(--dlabsos-fs-lg);
        font-weight: var(--dlabsos-fw-medium);
        text-shadow: 0 1px 10px rgb(0 0 0 / 0.4);
    }

    /* Extra gap between name and PIN box. */
    .lock-pin {
        margin-top: var(--dlabsos-space-3);
    }

    .lock-error {
        font-size: var(--dlabsos-fs-sm);
        color: #ffd7d5;
        text-shadow: 0 1px 8px rgb(0 0 0 / 0.5);
    }

    .lock-hint {
        font-size: var(--dlabsos-fs-sm);
        opacity: 0.75;
    }
</style>
