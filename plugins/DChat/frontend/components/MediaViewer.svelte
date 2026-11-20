<script>
    // Fullscreen media lightbox: sent images/videos, swipe/arrows between items in the conversation. items = [{ src, kind:'image'|'video', name }].
    import { onMount, onDestroy } from 'svelte';
    import { Icon } from '@dlabsos/ui';
    import { scopedT } from '@dlabsos/i18n';
    const t = scopedT('dchat');

    export let items = [];
    export let index = 0;
    export let onClose = () => {};

    $: cur = items[index] || null;
    $: hasNav = items.length > 1;

    function prev() { if (index > 0) index -= 1; }
    function next() { if (index < items.length - 1) index += 1; }

    function onKey(e) {
        if (e.key === 'Escape') { onClose(); return; }
        const tag = e.target?.tagName;
        if (tag === 'VIDEO' || tag === 'INPUT' || tag === 'TEXTAREA') return;
        if (e.key === 'ArrowLeft') prev();
        else if (e.key === 'ArrowRight') next();
    }

    let startX = null;
    function down(e) {
        if (e.target?.closest?.('video, button, a')) { startX = null; return; }
        startX = e.clientX;
    }
    function up(e) {
        if (startX == null) return;
        const dx = e.clientX - startX;
        startX = null;
        if (Math.abs(dx) > 60) { if (dx < 0) next(); else prev(); }
    }

    onMount(() => window.addEventListener('keydown', onKey));
    onDestroy(() => window.removeEventListener('keydown', onKey));
</script>

<div class="mv" on:click|self={onClose}>
    <div class="mv-head">
        <span class="mv-name">{cur?.name || ''}</span>
        {#if hasNav}<span class="mv-count">{index + 1}/{items.length}</span>{/if}
        <span class="mv-spacer"></span>
        {#if cur?.src}
            <a class="mv-btn" href={cur.src} download={cur.name} title={$t('ui.viewer.download')} aria-label={$t('ui.viewer.download')}><Icon name="file" size={18} /></a>
        {/if}
        <button class="mv-btn" on:click={onClose} title={$t('ui.viewer.close')} aria-label={$t('ui.viewer.close')}><Icon name="x" size={20} /></button>
    </div>

    <div class="mv-stage" on:pointerdown={down} on:pointerup={up} on:click|self={onClose}>
        {#if hasNav && index > 0}
            <button class="mv-arrow left" on:click|stopPropagation={prev} aria-label={$t('ui.viewer.prev')}><Icon name="chevron-left" size={26} /></button>
        {/if}

        {#if cur?.kind === 'video'}
            <!-- svelte-ignore a11y-media-has-caption -->
            {#key cur.src}
                <video class="mv-media" src={cur.src} controls autoplay playsinline></video>
            {/key}
        {:else if cur}
            <img class="mv-media" src={cur.src} alt={cur.name} />
        {/if}

        {#if hasNav && index < items.length - 1}
            <button class="mv-arrow right" on:click|stopPropagation={next} aria-label={$t('ui.viewer.next')}><Icon name="chevron-right" size={26} /></button>
        {/if}
    </div>
</div>

<style>
    @layer dlabsos.components {
        /* Fixed dark lightbox (not theme-aware): media overlay. */
        .mv { position: absolute; inset: 0; z-index: 30; display: flex; flex-direction: column; background: rgba(0, 0, 0, 0.92); }
        .mv-head { display: flex; align-items: center; gap: 0.6rem; padding: 0.5rem 0.75rem; color: #fff; font-size: 0.85rem; }
        .mv-name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; max-width: 50%; }
        .mv-count { opacity: 0.7; font-variant-numeric: tabular-nums; }
        .mv-spacer { flex: 1; }
        .mv-btn {
            width: 34px; height: 34px; border-radius: var(--dlabsos-radius-full); border: none; cursor: pointer;
            display: grid; place-items: center; color: #fff; background: rgba(255, 255, 255, 0.14);
        }
        .mv-btn:hover { background: rgba(255, 255, 255, 0.26); }
        .mv-stage { flex: 1; position: relative; display: grid; place-items: center; min-height: 0; padding: 0.5rem; }
        .mv-media { max-width: 100%; max-height: 100%; object-fit: contain; border-radius: var(--dlabsos-radius-sm); }
        .mv-arrow {
            position: absolute; top: 50%; transform: translateY(-50%); z-index: 2;
            width: 42px; height: 42px; border-radius: var(--dlabsos-radius-full); border: none; cursor: pointer;
            display: grid; place-items: center; color: #fff; background: rgba(0, 0, 0, 0.4);
        }
        .mv-arrow:hover { background: rgba(0, 0, 0, 0.65); }
        .mv-arrow.left { left: 10px; }
        .mv-arrow.right { right: 10px; }
    }
</style>
