<script>
    import { onMount, onDestroy } from 'svelte';
    import { Toolbar, Input, Select, DataGrid, Badge, DropdownMenu, Button, EmptyState } from '@dlabsos/ui';
    import { personLabel, shortId } from './meshApi.js';

    export let ctx;
    export let api;
    export let names = {};

    const POLL_MS = 10000;
    let rows = [];
    let loaded = false;
    // filter choices keep every value seen, so narrowing the list does not empty its own dropdowns
    let seenPeers = new Set();
    let seenCapabilities = new Set();
    let seenDecisions = new Set();
    let request = 0;
    let timer = null;
    let denied = new Set();

    async function loadDenied() {
        try {
            denied = new Set(await api.denied());
        } catch {
            // keep the last known set
        }
    }

    const t = ctx.t;
    const TONE = { allowed: 'success', answered: 'success', denied: 'danger', dropped: 'neutral', queued: 'warn' };

    let search = '';
    let peer = '';
    let capability = '';
    let decision = '';
    let sortKey = 'at';
    let sortDir = 'desc';

    $: peerOptions = [...seenPeers].map((id) => ({ value: id, label: names[id] ? `${names[id]} (${shortId(id)})` : shortId(id) }));
    $: capabilityOptions = [...seenCapabilities];
    $: decisionOptions = [...seenDecisions];
    $: q = search.trim().toLowerCase();
    // member, capability, and decision filter on the server (the log keeps more than one page); text search narrows the page
    $: load(peer, capability, decision);
    $: shown = rows.filter((r) => !q || [r.input, r.summary, r.capability, r.reason, personLabel(names, r.sender)].some((v) => typeof v === 'string' && v.toLowerCase().includes(q)));

    async function load() {
        const mine = ++request;
        let items;
        try {
            items = await api.audit({ sender: peer, capability, decision });
        } catch {
            return;
        }
        if (mine !== request) return;
        rows = items;
        loaded = true;
        seenPeers = new Set([...seenPeers, ...items.map((r) => r.sender)]);
        seenCapabilities = new Set([...seenCapabilities, ...items.map((r) => r.capability).filter(Boolean)]);
        seenDecisions = new Set([...seenDecisions, ...items.map((r) => r.decision).filter(Boolean)]);
    }

    onMount(() => {
        loadDenied();
        timer = setInterval(() => document.visibilityState === 'visible' && (load(), loadDenied()), POLL_MS);
    });
    onDestroy(() => {
        request++;
        clearInterval(timer);
    });

    $: columns = [
        { key: 'at', label: $t('agents.audit.time'), sortable: true, width: 150 },
        { key: 'sender', label: $t('agents.field.from'), sortable: true, sortValue: (r) => personLabel(names, r.sender) },
        { key: 'project', label: $t('agents.field.project'), sortValue: (r) => r.project_uid ?? '' },
        { key: 'capability', label: $t('agents.field.capability'), sortable: true },
        { key: 'input', label: $t('agents.audit.input') },
        { key: 'decision', label: $t('agents.audit.decision'), sortable: true },
        { key: 'summary', label: $t('agents.audit.summary') },
        { key: 'cost', label: $t('agents.audit.cost'), sortable: true, width: 80, align: 'right' },
        { key: 'menu', label: '', width: 48 },
    ];

    async function setDeny(sender, deny) {
        if (deny) {
            const ok = await ctx.ui.confirm({ message: $t('agents.audit.denyConfirm', { name: personLabel(names, sender) }), confirmLabel: $t('agents.audit.deny') });
            if (!ok) return;
        }
        try {
            await api.deny(sender, deny);
            ctx.ui.toast({ message: $t(deny ? 'agents.audit.denied' : 'agents.audit.allowed', { name: personLabel(names, sender) }), variant: 'success' });
        } catch (e) {
            ctx.ui.toast({ message: e.message, variant: 'danger' });
        }
        load();
        loadDenied();
    }
</script>

<div class="audit">
    <Toolbar>
        <Input icon="search" bind:value={search} placeholder={$t('agents.audit.search')} />
        <Select bind:value={peer} options={[{ value: '', label: $t('agents.audit.allPeers') }, ...peerOptions]} />
        <Select bind:value={capability} options={[{ value: '', label: $t('agents.audit.allCapabilities') }, ...capabilityOptions]} />
        <Select bind:value={decision} options={[{ value: '', label: $t('agents.audit.allDecisions') }, ...decisionOptions]} />
    </Toolbar>
    {#if loaded && !rows.length && !peer && !capability && !decision}
        <EmptyState title={$t('agents.audit.emptyTitle')} description={$t('agents.audit.emptyBody')} />
    {:else}
        <DataGrid {columns} rows={shown} rowKey={(r) => r.id} bind:sortKey bind:sortDir>
            <svelte:fragment slot="cell" let:row let:column>
                {#if column.key === 'at'}
                    {row.at ? new Date(row.at).toLocaleString() : ''}
                {:else if column.key === 'sender'}
                    <span title={row.sender}>{personLabel(names, row.sender)}</span>
                    {#if names[row.sender]}<span class="endpoint">{shortId(row.sender)}</span>{/if}
                {:else if column.key === 'project'}
                    {row.project_uid ? `${row.project_provider}/${row.project_uid}` : ''}{row.thread_id ? ` · ${row.thread_id.slice(0, 8)}` : ''}
                {:else if column.key === 'decision'}
                    <Badge variant={TONE[row.decision] ?? 'neutral'}>{row.decision}</Badge>
                    {#if row.reason}<Badge variant="neutral">{row.reason}</Badge>{/if}
                    {#if row.owner_decision}<Badge variant="accent">{row.owner_decision}</Badge>{/if}
                {:else if column.key === 'summary'}
                    {row.result ? `${row.result}: ` : ''}{row.summary ?? ''}{row.tools?.length ? ` (${row.tools.join(', ')})` : ''}
                {:else if column.key === 'cost'}
                    {row.cost ? Number(row.cost).toFixed(4) : ''}
                {:else if column.key === 'menu'}
                    <DropdownMenu items={denied.has(row.sender)
                        ? [{ label: $t('agents.audit.allow'), onSelect: () => setDeny(row.sender, false) }]
                        : [{ label: $t('agents.audit.deny'), danger: true, onSelect: () => setDeny(row.sender, true) }]} align="end">
                        <Button slot="trigger" as="span" variant="ghost" size="sm" iconOnly icon="more-horizontal" aria-label={$t('agents.audit.rowMenu')} />
                    </DropdownMenu>
                {:else}
                    {row[column.key] ?? ''}
                {/if}
            </svelte:fragment>
            <svelte:fragment slot="empty">
                <EmptyState compact title={$t('agents.audit.filterEmpty')} />
            </svelte:fragment>
        </DataGrid>
    {/if}
</div>

<style>
    .endpoint {
        display: block;
        font-size: 0.75rem;
        color: var(--dlabsos-text-muted);
    }
    .audit {
        display: flex;
        flex-direction: column;
        gap: 0.5rem;
    }
</style>
