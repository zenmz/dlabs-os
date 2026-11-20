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
    $: filterOptions = ['live', 'waiting', 'closed', 'all'].map((value) => ({ value, label: $t(`agents.threads.${value}`) }));
    $: if (selectedId !== null) load(selectedId, threads);

    const projectLabel = (ref) => (ref?.provider && ref?.uid ? `${ref.provider}/${ref.uid}` : '—');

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
    <Sidebar key="ai-chat-agent-threads" min={280}>
        <SegmentedControl options={filterOptions} bind:value={filter} size="sm" />
        <ListBox items={filtered} getId={(th) => th.id} bind:activeIndex label={$t('agents.threads.list')}
            on:activate={(e) => (selectedId = e.detail.item.id)}>
            <svelte:fragment slot="item" let:item>
                <ListItem title={item.topic || $t('agents.threads.untitled')} description={projectLabel(item.project_ref)}
                    selected={item.id === selectedId}>
                    <svelte:fragment slot="trailing">
                        <Badge variant={STATE_TONE[item.state] ?? 'neutral'}>{$t(`agents.threads.${item.state}`)}</Badge>
                        <Badge variant="neutral">{item.turns}/{item.max_turns}</Badge>
                    </svelte:fragment>
                </ListItem>
            </svelte:fragment>
            <svelte:fragment slot="empty">
                <EmptyState compact title={$t('agents.threads.filterEmpty')} />
            </svelte:fragment>
        </ListBox>
    </Sidebar>
    <Content>
        {#if !threads.length}
            <EmptyState title={$t('agents.threads.emptyTitle')} description={$t('agents.threads.emptyBody')} />
        {:else if !detail}
            <EmptyState compact title={$t('agents.threads.pick')} />
        {:else}
            {@const th = detail.thread}
            <div class="thread-head">
                <PropertyGrid items={[
                    { key: $t('agents.field.topic'), value: th.topic || $t('agents.threads.untitled') },
                    { key: $t('agents.field.project'), value: projectLabel(th.project_ref) },
                    { key: $t('agents.threads.openedBy'), value: th.role === 'opener' ? $t('agents.threads.thisNode') : personLabel(names, th.opener) },
                    { key: $t('agents.threads.participants'), value: (th.participants ?? []).map(participantLabel).join(', ') },
                    { key: $t('agents.field.state'), value: th.state === 'closed' ? `${$t('agents.threads.closed')} · ${th.close_reason ?? ''}` : $t(`agents.threads.${th.state}`) },
                ]} />
                <Meter value={th.turns} max={th.max_turns} />
                {#if th.state !== 'closed'}
                    <Button variant="danger" loading={stopping} on:click={stop}>{$t('agents.threads.stop')}</Button>
                {/if}
            </div>
            {#if !detail.turns.length}
                <EmptyState compact title={$t('agents.threads.noTurns')} />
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
