<script>
    import { onMount, onDestroy } from 'svelte';
    import { Tabs, SegmentedControl, Toolbar, Content } from '@dlabsos/ui';
    import ApprovalsView from './ApprovalsView.svelte';
    import RequestsView from './RequestsView.svelte';
    import ThreadsView from './ThreadsView.svelte';
    import AuditView from './AuditView.svelte';
    import ReposView from './ReposView.svelte';
    import { createMeshApi, contactNames } from './meshApi.js';

    export let ctx;

    const t = ctx.t;
    const api = createMeshApi(ctx.apiBase);
    const POLL_MS = 10000;
    const TABS = ['approvals', 'requests', 'threads', 'audit', 'repos'];

    let active = TABS.includes(ctx.args?.tab) ? ctx.args.tab : 'approvals';
    let names = {};
    let queue = [];
    let proposals = [];
    let requests = [];
    let threads = [];
    let audit = [];
    let repos = [];
    let presence = null;
    let presenceValue = 'auto';
    let timer = null;
    let loading = false;

    $: tabs = [
        { value: 'approvals', label: $t('agents.tab.approvals'), badge: queue.length + proposals.length || undefined },
        { value: 'requests', label: $t('agents.tab.requests') },
        { value: 'threads', label: $t('agents.tab.threads'), badge: threads.filter((th) => th.state !== 'closed').length || undefined },
        { value: 'audit', label: $t('agents.tab.audit') },
        { value: 'repos', label: $t('agents.tab.repos'), badge: repos.filter((r) => r.repo_hint && !r.bound).length || undefined },
    ];
    $: presenceOptions = [
        { value: 'auto', label: $t('agents.presence.auto') },
        ...['online', 'away', 'busy', 'focus'].map((s) => ({ value: s, label: $t(`agents.presence.${s}`) })),
    ];

    async function settle(promise, fallback) {
        try {
            return await promise;
        } catch {
            return fallback;
        }
    }

    async function refresh() {
        if (loading) return;
        loading = true;
        [queue, proposals, requests, threads, audit, repos, presence] = await Promise.all([
            settle(api.queue(), queue), settle(api.proposals(), proposals), settle(api.requests(), requests),
            settle(api.threads(), threads), settle(api.audit(), audit), settle(api.repos(), repos), settle(api.presence(), presence),
        ]);
        presenceValue = presence?.manual?.status ?? 'auto';
        loading = false;
    }

    async function changePresence(e) {
        const value = e.detail;
        try {
            presence = await api.setPresence(value === 'auto' ? null : value);
        } catch (err) {
            ctx.ui.toast({ message: err.message, variant: 'danger' });
        }
        presenceValue = presence?.manual?.status ?? 'auto';
    }

    function tick() {
        if (document.visibilityState === 'visible') refresh();
    }

    onMount(async () => {
        ctx.window?.onArgs?.((args) => {
            if (TABS.includes(args?.tab)) active = args.tab;
        });
        names = await contactNames(ctx.p2p);
        await refresh();
        timer = setInterval(tick, POLL_MS);
    });
    onDestroy(() => clearInterval(timer));
</script>

<div class="agents">
    <Toolbar>
        <Tabs {tabs} bind:active />
        <svelte:fragment slot="end">
            <span class="presence-label">{$t('agents.presence.label', { state: $t(`agents.presence.${presence?.presence ?? 'online'}`) })}</span>
            <SegmentedControl options={presenceOptions} bind:value={presenceValue} size="sm" on:change={changePresence} />
        </svelte:fragment>
    </Toolbar>
    <Content>
        {#if active === 'approvals'}
            <ApprovalsView {ctx} {api} {names} {queue} {proposals} onChanged={refresh} />
        {:else if active === 'requests'}
            <RequestsView {ctx} {names} {requests} />
        {:else if active === 'threads'}
            <ThreadsView {ctx} {api} {names} {threads} onChanged={refresh} />
        {:else if active === 'audit'}
            <AuditView {ctx} {api} {names} rows={audit} onChanged={refresh} />
        {:else}
            <ReposView {ctx} {api} {repos} onChanged={refresh} />
        {/if}
    </Content>
</div>

<style>
    .agents {
        display: flex;
        flex-direction: column;
        height: 100%;
        min-height: 0;
    }
    .presence-label {
        font-size: 0.8rem;
        color: var(--dlabsos-text-muted);
    }
</style>
