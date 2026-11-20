<script>
    import { onMount, onDestroy } from 'svelte';
    import { Tabs, Toolbar, Content, Button, StatusDot } from '@dlabsos/ui';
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
    let repos = [];
    let presence = null;
    let timer = null;
    let loading = false;
    let refreshAgain = false;
    let destroyed = false;
    let calendarAvailable = false;

    $: tabs = [
        { value: 'approvals', label: $t('agents.tab.approvals'), badge: queue.length + proposals.length || undefined },
        { value: 'requests', label: $t('agents.tab.requests') },
        { value: 'threads', label: $t('agents.tab.threads'), badge: threads.filter((th) => th.state !== 'closed').length || undefined },
        { value: 'audit', label: $t('agents.tab.audit') },
        { value: 'repos', label: $t('agents.tab.repos'), badge: repos.filter((r) => r.repo_hint && !r.bound).length || undefined },
    ];
    const PRESENCE_DOT = { online: 'running', away: 'neutral', busy: 'warn', focus: 'stopped' };

    async function settle(promise, fallback) {
        try {
            return await promise;
        } catch {
            return fallback;
        }
    }

    async function refresh() {
        if (loading) {
            // a change made during a poll must still show: run once more when this one ends
            refreshAgain = true;
            return;
        }
        loading = true;
        // each list shows as soon as its own answer arrives
        await Promise.all([
            settle(api.queue(), queue).then((v) => (queue = v)),
            settle(api.proposals(), proposals).then((v) => (proposals = v)),
            settle(api.requests(), requests).then((v) => (requests = v)),
            settle(api.threads(), threads).then((v) => (threads = v)),
            settle(api.repos(), repos).then((v) => (repos = v)),
            settle(api.presence(), presence).then((v) => (presence = v)),
        ]);
        loading = false;
        if (refreshAgain && !destroyed) {
            refreshAgain = false;
            refresh();
        }
    }

    // DCalendar owns the presence switch; this window only shows the state and links there when it is installed.
    function openPresence() {
        ctx.openIntent?.({ slug: 'dcalendar' });
    }

    function tick() {
        if (document.visibilityState === 'visible') refresh();
    }

    onMount(() => {
        timer = setInterval(tick, POLL_MS);
        ctx.window?.onArgs?.((args) => {
            if (TABS.includes(args?.tab)) active = args.tab;
        });
        // names come from the P2P daemon, which may be slow or down; the lists must not wait for them
        contactNames(ctx.p2p).then((loaded) => {
            if (!destroyed) names = loaded;
        });
        ctx.canOpenIntent?.({ slug: 'dcalendar' }).then((ok) => {
            if (!destroyed) calendarAvailable = ok;
        });
        refresh();
    });
    onDestroy(() => {
        destroyed = true;
        clearInterval(timer);
    });
</script>

<div class="agents">
    <Toolbar>
        <Tabs {tabs} bind:active />
        <svelte:fragment slot="end">
            {#if presence}
                <StatusDot state={PRESENCE_DOT[presence.presence] ?? 'neutral'} />
                <span class="presence-label">{$t('agents.presence.label', { state: $t(`agents.presence.${presence.presence}`) })}</span>
                {#if calendarAvailable}
                    <Button variant="ghost" size="sm" on:click={openPresence}>{$t('agents.presence.change')}</Button>
                {/if}
            {/if}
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
            <AuditView {ctx} {api} {names} />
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
