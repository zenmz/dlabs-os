<script>
    import { Icon, Spinner } from '@dlabsos/ui';
    import { ensureOwnerCatalog, onOwnerLicenseChange, ownerLicenseBlocked, ownerOf, ready, rendererProps, resolve } from '@dlabsos/kernel/lib/cardRegistry.js';
    import { useDchat } from '../context.js';

    let { card, peer } = $props();

    const { ctx } = useDchat();
    const t = ctx.t;

    const slug = $derived(ownerOf(card.kind) ?? card.kind);
    const props = $derived(rendererProps(card.kind, { ref: card.ref, peer }));
    let phase = $state('loading');
    let Component = $state(null);
    let licenseTick = $state(0);

    $effect(() => {
        const kind = card.kind;
        let off = null;
        let stopped = false;
        ready().then(() => {
            if (!stopped) off = onOwnerLicenseChange(kind, () => { licenseTick += 1; });
        }, () => {});
        return () => { stopped = true; off?.(); };
    });

    $effect(() => {
        const kind = card.kind;
        void licenseTick;
        phase = 'loading';
        Component = null;
        let cancelled = false;
        (async () => {
            await ready();
            const entry = resolve(kind);
            if (!entry) return 'missing';
            if (await ownerLicenseBlocked(kind)) return 'locked';
            const [mod] = await Promise.all([entry.load(), ensureOwnerCatalog(kind)]);
            if (typeof mod?.default !== 'function') throw new Error(`card ${kind} has no component`);
            if (!cancelled) Component = mod.default;
            return 'ready';
        })().then(
            (next) => { if (!cancelled) phase = next; },
            (error) => {
                console.warn(`[dchat] card ${kind} failed to load`, error);
                if (!cancelled) phase = 'failed';
            },
        );
        return () => { cancelled = true; };
    });

    // The owner's own window runs the license gate, which is where a trial may start; the card never does.
    function openOwner() {
        ctx.openWindow?.({ pluginSlug: slug });
    }

    function rendererFailed(error) {
        console.warn(`[dchat] card ${card.kind} failed to render`, error);
    }
</script>

{#if phase === 'missing'}
    <div class="dcv-card-stub"><Icon name="package" size={13} /> {$t('card.notInstalled', { slug })}</div>
{:else if phase === 'locked'}
    <div class="dcv-card-stub">
        <Icon name="lock" size={13} /> {$t('card.locked', { slug })}
        <button type="button" class="dcv-card-open" onclick={openOwner}>{$t('card.openOwner', { slug })}</button>
    </div>
{:else if phase === 'failed'}
    <div class="dcv-card-stub"><Icon name="circle-alert" size={13} /> {$t('card.loadFailed', { slug })}</div>
{:else if phase === 'ready' && Component}
    <svelte:boundary onerror={rendererFailed}>
        <Component {...props} />
        {#snippet failed()}
            <div class="dcv-card-stub"><Icon name="circle-alert" size={13} /> {$t('card.loadFailed', { slug })}</div>
        {/snippet}
    </svelte:boundary>
{:else}
    <div class="dcv-card-stub"><Spinner size={13} /></div>
{/if}

<style>
    .dcv-card-stub {
        display: flex;
        align-items: center;
        gap: 6px;
        padding: 8px 12px;
        border: 1px dashed var(--dlabsos-border);
        border-radius: var(--dlabsos-radius-md, 10px);
        color: var(--dlabsos-text-muted);
        font-size: 12px;
        min-width: 200px;
    }
    .dcv-card-open {
        margin-left: auto;
        border: 0;
        background: none;
        color: var(--dlabsos-accent, inherit);
        font: inherit;
        cursor: pointer;
        text-decoration: underline;
    }
</style>
