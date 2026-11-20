<script>
    import { onDestroy, onMount } from 'svelte';

    export let ctx = null;

    const t = ctx.t;

    const boot = (typeof window !== 'undefined' && window.__DLABS_BOOT__) || {};
    $: ownerName = (boot.displayName || '').trim() || $t('greeting.defaultName');

    const API_BASE = ctx?.apiBase || '/api/greeting';

    const dateFormatter = new Intl.DateTimeFormat('id-ID', { weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' });
    const hmFormatter = new Intl.DateTimeFormat('id-ID', { hour: '2-digit', minute: '2-digit', hour12: false });

    let now = new Date();
    let timer;

    let quip = '';
    let refreshing = false;

    async function loadQuip(method, path) {
        try {
            const res = await fetch(`${API_BASE}${path}`, {
                method,
                headers: { Accept: 'application/json' },
            });
            if (!res.ok) return;
            const data = await res.json().catch(() => ({}));
            quip = (data.quip || '').trim();
        } catch {
            // decorative; failure must not disturb the desktop
        }
    }

    async function refresh() {
        if (refreshing) return;
        refreshing = true;
        await loadQuip('POST', '/quip/refresh');
        refreshing = false;
    }

    onMount(async () => {
        timer = setInterval(() => { now = new Date(); }, 1_000);
        await loadQuip('GET', '/quip');
        if (!quip) {
            await loadQuip('POST', '/quip/refresh');
        }
    });
    onDestroy(() => clearInterval(timer));

    $: dateLabel = dateFormatter.format(now);
    $: hmLabel = hmFormatter.format(now);
    $: secLabel = String(now.getSeconds()).padStart(2, '0');
</script>

<div class="greeting">
    <div class="greeting-clock">
        <span class="greeting-hm">{hmLabel}</span><span class="greeting-sec">{secLabel}</span>
    </div>
    <p class="greeting-date">{dateLabel}</p>
    <h1 class="greeting-title">{$t('greeting.hello', { name: ownerName })}</h1>
    {#if quip}
        <div class="greeting-quip-row">
            <p class="greeting-quip">{quip}</p>
            <button
                class="greeting-refresh"
                class:is-spin={refreshing}
                on:click={refresh}
                disabled={refreshing}
                title={$t('greeting.newQuip')}
                aria-label={$t('greeting.newQuip')}
            >
                <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                    <path d="M21 12a9 9 0 1 1-2.64-6.36" />
                    <polyline points="21 3 21 9 15 9" />
                </svg>
            </button>
        </div>
    {/if}
</div>

<style>
    .greeting {
        position: relative;
        width: 100%;
        height: 100%;
        box-sizing: border-box;
        padding: 0.9rem 1.4rem 1.1rem;
        pointer-events: none;
        display: flex;
        flex-direction: column;
        justify-content: flex-start;
        align-items: center;
        text-align: center;
        /* no backdrop material: text-shadow alone keeps it legible over the wallpaper */
        color: var(--dlabsos-text);
        text-shadow: 0 1px 8px rgb(0 0 0 / 0.25);
        overflow: hidden;
        /* children size against this card (cqw/cqh, @container), not the viewport */
        container-type: size;
        container-name: greeting;
    }

    /* tabular-nums keeps the clock from jittering when the seconds change */
    .greeting-clock {
        display: flex;
        align-items: baseline;
        justify-content: center;
        gap: 0.25rem;
        font-family: var(--font-sans);
        font-variant-numeric: tabular-nums;
        line-height: 1;
        margin-bottom: 0.15rem;
    }

    .greeting-hm {
        font-size: clamp(2.2rem, 22cqw, 3.5rem);
        font-weight: var(--dlabsos-fw-light);
        letter-spacing: -0.02em;
    }

    .greeting-sec {
        font-size: clamp(1rem, 9cqw, 1.4rem);
        font-weight: var(--dlabsos-fw-regular);
        letter-spacing: 0.01em;
        opacity: 0.72;
    }

    .greeting-date {
        font-size: var(--dlabsos-fs-sm);
        font-weight: var(--dlabsos-fw-medium);
        letter-spacing: 0.01em;
        opacity: 0.9;
        margin: 0 0 var(--dlabsos-space-3);
    }

    .greeting-title {
        font-size: 1.9rem;
        font-weight: var(--dlabsos-fw-semibold);
        line-height: 1.15;
        margin: 0 0 var(--dlabsos-space-1);
        text-wrap: balance;
    }

    .greeting-quip-row {
        display: flex;
        align-items: flex-start;
        justify-content: center;
        gap: 0.35rem;
    }

    .greeting-quip {
        font-style: italic;
        font-size: var(--dlabsos-fs-md);
        font-weight: var(--dlabsos-fw-regular);
        opacity: 0.82;
        margin: 0;
        text-wrap: balance;
    }

    /* the card is pointer-events:none, so the button opts back in */
    .greeting-refresh {
        pointer-events: auto;
        flex-shrink: 0;
        margin-top: 0.15rem;
        padding: 0.1rem;
        background: none;
        border: none;
        color: inherit;
        cursor: pointer;
        opacity: 0.45;
        transition: opacity 0.15s ease;
    }

    .greeting-refresh:hover { opacity: 0.9; }
    .greeting-refresh:disabled { cursor: default; }

    .greeting-refresh svg {
        display: block;
        width: 0.9rem;
        height: 0.9rem;
    }

    .greeting-refresh.is-spin svg {
        animation: greeting-spin 0.8s linear infinite;
    }

    @keyframes greeting-spin {
        to { transform: rotate(360deg); }
    }

    /* hide least essential parts first (quip, title, date) instead of overflowing; clock stays */
    @container greeting (max-height: 11rem) {
        .greeting-quip-row { display: none; }
    }
    @container greeting (max-height: 7.5rem) {
        .greeting-title { display: none; }
    }
    @container greeting (max-height: 5rem) {
        .greeting-date { display: none; }
    }
</style>
