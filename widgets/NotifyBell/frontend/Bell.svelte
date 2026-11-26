<script>
    import { onDestroy, onMount } from 'svelte';
    import { WidgetCard, Badge, ListItem, Toggle, Muted } from '@dlabsos/ui';

    export let ctx;

    const t = ctx.t;
    const center = ctx.notify.center;
    const unread = center.unread;
    let recent = [];
    let dnd = false;

    const openCenter = () => ctx.openWindow({ pluginSlug: 'dnotify' });

    async function load() {
        try {
            recent = (await center.list({ unread: true, limit: 5 })).items ?? [];
        } catch { recent = []; }
    }

    async function setDnd(manual) {
        try {
            dnd = (await center.setPrefs({ dnd: { manual } })).dnd.manual;
        } catch (err) {
            ctx.ui.toast({ message: err.message, variant: 'danger' });
        }
    }

    async function openItem(n) {
        if (n.intent?.slug) ctx.openIntent(n.intent);
        await center.markRead([n.id]);
    }

    let stop = null;
    onMount(async () => {
        try { dnd = (await center.prefs()).dnd.manual; } catch { /* stays off */ }
        await load();
        stop = center.onChange(async () => {
            await load();
            try { dnd = (await center.prefs()).dnd.manual; } catch { /* keep */ }
        });
    });
    onDestroy(() => stop?.());
</script>

<WidgetCard onClick={openCenter} sourceId="dnotify" label={$t('bell.label')}>
    <div class="nb">
        <div class="nb-head">
            <span class="nb-title">{$t('bell.title')}</span>
            {#if $unread}<Badge variant="count" text={String($unread)} />{/if}
        </div>
        {#if recent.length === 0}
            <Muted>{$t('bell.empty')}</Muted>
        {:else}
            {#each recent as n (n.id)}
                <ListItem icon={n.icon ?? 'bell'} title={n.title ?? n.title_key ?? n.kind} description={n.body ?? ''} truncate unread on:click={(e) => { e.detail?.stopPropagation?.(); openItem(n); }} />
            {/each}
        {/if}
        <!-- svelte-ignore a11y-click-events-have-key-events a11y-no-static-element-interactions -->
        <div class="nb-dnd" on:click|stopPropagation on:keydown|stopPropagation>
            <Toggle checked={dnd} on:change={(e) => setDnd(e.target.checked)}>{$t('bell.dnd')}</Toggle>
        </div>
    </div>
</WidgetCard>

<style>
    .nb { display: flex; flex-direction: column; gap: var(--dlabsos-space-2, 0.5rem); min-height: 0; }
    .nb-head { display: flex; align-items: center; justify-content: space-between; }
    .nb-title { font-weight: 600; }
    .nb-dnd { margin-top: auto; }
</style>
