<script>
    import { Split, Sidebar, Content, SegmentedControl, ListBox, ListItem, Badge, Meter, Button, EmptyState, VirtualList, MessageBubble, PropertyGrid } from '@dlabsos/ui';
    import PeerText from './PeerText.svelte';
    import { personLabel } from './meshApi.js';

    export let ctx;
    export let api;
    export let names = {};
    export let threads = [];
    export let onChanged = () => {};

    const t = ctx.t;
    const STATE_TONE = { live: 'success', waiting: 'warn', closed: 'neutral' };

    let filter = 'live';
    let selectedId = null;
    let detail = null;
    let activeIndex = 0;
    let stopping = false;

    $: filtered = threads.filter((th) => filter === 'all' || th.state === filter);
    $: counts = threads.reduce((acc, th) => ({ ...acc, [th.state]: (acc[th.state] ?? 0) + 1 }), {});
    $: filterOptions = [
        { value: 'live', label: `${$t('agents.threads.live')} (${counts.live ?? 0})` },
        { value: 'waiting', label: `${$t('agents.threads.waiting')} (${counts.waiting ?? 0})` },
        { value: 'closed', label: `${$t('agents.threads.closed')} (${counts.closed ?? 0})` },
        { value: 'all', label: $t('agents.threads.all') },
    ];
    $: if (selectedId !== null) load(selectedId, threads);

    function participantLabel(p) {
        const [agent, endpoint] = String(p).split('@');
        return `${agent}@${personLabel(names, endpoint)}`;
    }

    async function load(id) {
        try {
            const data = await api.thread(id);
            if (selectedId === id) detail = data;
        } catch (e) {
            ctx.ui.toast({ message: e.message, variant: 'danger' });
        }
    }

    async function stop() {
        if (!detail || stopping) return;
        const ok = await ctx.ui.confirm({ message: $t('agents.threads.stopConfirm'), confirmLabel: $t('agents.threads.stop') });
        if (!ok) return;
        stopping = true;
        try {
            await api.stopThread(detail.thread.id);
        } catch (e) {
            ctx.ui.toast({ message: e.message, variant: 'danger' });
        } finally {
            stopping = false;
            onChanged();
        }
    }
</script>

<Split>
    <Sidebar key="ai-chat-agent-threads" min={220}>
        <SegmentedControl options={filterOptions} bind:value={filter} size="sm" />
        <ListBox items={filtered} getId={(th) => th.id} bind:activeIndex label={$t('agents.threads.list')}
            on:activate={(e) => (selectedId = e.detail.item.id)}>
            <svelte:fragment slot="item" let:item>
                <ListItem title={item.topic || $t('agents.threads.untitled')} description={`${item.project_ref?.provider}/${item.project_ref?.uid}`}
                    selected={item.id === selectedId}>
                    <svelte:fragment slot="trailing">
                        <Badge variant={STATE_TONE[item.state] ?? 'neutral'}>{$t(`agents.threads.${item.state}`)}</Badge>
                        <Badge variant="neutral">{item.turns}/{item.max_turns}</Badge>
                    </svelte:fragment>
                </ListItem>
            </svelte:fragment>
            <svelte:fragment slot="empty">
                <EmptyState compact description={$t('agents.threads.filterEmpty')} />
            </svelte:fragment>
        </ListBox>
    </Sidebar>
    <Content>
        {#if !threads.length}
            <EmptyState title={$t('agents.threads.emptyTitle')} description={$t('agents.threads.emptyBody')} />
        {:else if !detail}
            <EmptyState compact description={$t('agents.threads.pick')} />
        {:else}
            {@const th = detail.thread}
            <div class="thread-head">
                <PropertyGrid items={[
                    { key: $t('agents.field.topic'), value: th.topic || $t('agents.threads.untitled') },
                    { key: $t('agents.field.project'), value: `${th.project_ref?.provider}/${th.project_ref?.uid}` },
                    { key: $t('agents.threads.openedBy'), value: th.role === 'opener' ? $t('agents.threads.thisNode') : personLabel(names, th.opener) },
                    { key: $t('agents.threads.participants'), value: (th.participants ?? []).map(participantLabel).join(', ') },
                    { key: $t('agents.field.state'), value: th.state === 'closed' ? `${$t('agents.threads.closed')} · ${th.close_reason ?? ''}` : $t(`agents.threads.${th.state}`) },
                ]} />
                <Meter value={th.turns} max={th.max_turns} warnAt={Math.max(1, th.max_turns - 1)} dangerAt={th.max_turns} />
                {#if th.state !== 'closed'}
                    <Button variant="danger" loading={stopping} on:click={stop}>{$t('agents.threads.stop')}</Button>
                {/if}
            </div>
            {#if !detail.turns.length}
                <EmptyState compact description={$t('agents.threads.noTurns')} />
            {:else}
                <VirtualList items={detail.turns} getKey={(turn) => turn.id} anchor="end" dynamic height="100%">
                    <svelte:fragment slot="row" let:item>
                        <MessageBubble direction={item.direction === 'out' ? 'out' : 'in'} showSender
                            sender={`${item.capability ?? ''}@${personLabel(names, item.sender)} · #${item.turn} · ${$t(`agents.status.${item.status}`)}`}>
                            <svelte:fragment slot="text">
                                {#if item.direction === 'in' && item.text}
                                    <PeerText text={item.text} label={$t('agents.peerData', { name: personLabel(names, item.sender) })} />
                                {:else}
                                    {item.text ?? ''}
                                {/if}
                            </svelte:fragment>
                        </MessageBubble>
                    </svelte:fragment>
                </VirtualList>
            {/if}
        {/if}
    </Content>
</Split>

<style>
    .thread-head {
        display: flex;
        flex-direction: column;
        gap: 0.5rem;
        margin-bottom: 0.75rem;
    }
</style>
