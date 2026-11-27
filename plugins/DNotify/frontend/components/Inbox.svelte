<script>
    import { onDestroy, onMount } from 'svelte';
    import { PageHeader, Toolbar, SegmentedControl, Select, Button, ListItem, ListSection, EmptyState, Spinner } from '@dlabsos/ui';

    export let ctx;

    const t = ctx.t;
    const center = ctx.notify.center;
    const dayFmt = new Intl.DateTimeFormat(undefined, { weekday: 'long', day: 'numeric', month: 'long' });
    const timeFmt = new Intl.DateTimeFormat(undefined, { hour: '2-digit', minute: '2-digit' });

    let items = [];
    let loading = true;
    let show = 'all';
    let source = '';
    let names = {};

    $: sources = [{ value: '', label: $t('inbox.allSources') }, ...Object.keys(names).sort().map((slug) => ({ value: slug, label: names[slug] }))];
    $: groups = groupByDay(items);

    function groupByDay(list) {
        const out = [];
        for (const n of list) {
            const day = dayFmt.format(new Date(n.created_at));
            if (out.at(-1)?.day !== day) out.push({ day, items: [] });
            out.at(-1).items.push(n);
        }
        return out;
    }

    let request = 0;
    async function load() {
        const mine = ++request;
        try {
            const data = await center.list({ unread: show === 'unread', source: source || undefined, limit: 200 });
            if (mine !== request) return;
            items = data.items ?? [];
            for (const n of items) names[n.source] ??= n.source;
            names = names;
        } catch (err) {
            ctx.ui.toast({ message: err.message, variant: 'danger' });
        } finally {
            loading = false;
        }
    }

    async function openItem(n) {
        if (n.intent?.slug) ctx.openIntent(n.intent);
        if (!n.read_at) await center.markRead([n.id]);
    }

    async function markAll() {
        await center.markRead('all');
    }

    async function clearAll() {
        if (!(await ctx.ui.confirm({ message: $t('inbox.clearConfirm'), confirmLabel: $t('inbox.clear') }))) return;
        await center.remove('all');
    }

    let stop = null;
    onMount(async () => {
        try {
            for (const p of await ctx.api.sdk('packages')) names[p.slug] = p.name ?? p.slug;
            names.kernel = 'DLabsOS';
        } catch { /* names fall back to slugs */ }
        await load();
        stop = center.onChange(() => load());
    });
    onDestroy(() => stop?.());
</script>

<div class="dn-inbox">
    <PageHeader title={$t('nav.inbox')} nav={false}>
        <svelte:fragment slot="actions">
            <Button size="sm" on:click={markAll}>{$t('inbox.markAllRead')}</Button>
            <Button size="sm" variant="ghost" on:click={clearAll}>{$t('inbox.clear')}</Button>
        </svelte:fragment>
    </PageHeader>
    <Toolbar>
        <SegmentedControl size="sm" value={show} options={[{ value: 'all', label: $t('inbox.all') }, { value: 'unread', label: $t('inbox.unread') }]} on:change={(e) => { show = e.detail; load(); }} />
        <Select size="sm" bind:value={source} options={sources} on:change={load} />
    </Toolbar>

    <div class="dn-list">
        {#if loading}
            <Spinner />
        {:else if items.length === 0}
            <EmptyState icon="bell" title={$t('inbox.emptyTitle')} description={$t('inbox.emptyBody')} />
        {:else}
            {#each groups as group (group.day)}
                <ListSection title={group.day}>
                    {#each group.items as n (n.id)}
                        <ListItem
                            tone="neutral"
                            icon={n.icon ?? 'bell'}
                            title={n.title ?? n.title_key ?? n.kind}
                            description={n.body ?? ''}
                            meta={`${names[n.source] ?? n.source} · ${timeFmt.format(new Date(n.created_at))}`}
                            unread={!n.read_at}
                            on:click={() => openItem(n)}
                        />
                    {/each}
                </ListSection>
            {/each}
        {/if}
    </div>
</div>

<style>
    .dn-inbox { display: flex; flex-direction: column; height: 100%; min-height: 0; }
    .dn-list { flex: 1; min-height: 0; overflow: auto; padding: 0 var(--dlabsos-space-2) var(--dlabsos-space-2); }
</style>
