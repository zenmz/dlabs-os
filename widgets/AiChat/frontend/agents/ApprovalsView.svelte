<script>
    import { Card, PropertyGrid, CodeBlock, Button, Badge, EmptyState, SectionTitle } from '@dlabsos/ui';
    import { personLabel } from './meshApi.js';

    export let ctx;
    export let api;
    export let names = {};
    export let queue = [];
    export let proposals = [];
    export let onChanged = () => {};

    const t = ctx.t;
    let busy = {};
    // decided items stay hidden until the next list no longer has them, so a slow refresh cannot bring back a button
    let decided = new Set();

    const projectLabel = (ref) => (ref ? `${ref.provider}/${ref.uid}` : '—');
    const argsCode = (args) => JSON.stringify(args ?? {}, null, 2);
    const participantLabel = (p) => {
        const [agent, endpoint] = String(p).split('@');
        return `${agent}@${personLabel(names, endpoint)}`;
    };
    const queueKey = (item) => `q:${item.sender}:${item.corr_id}`;
    const proposalKey = (item) => `p:${item.id}`;

    $: visibleProposals = proposals.filter((p) => !decided.has(proposalKey(p)));
    $: visibleQueue = queue.filter((q) => !decided.has(queueKey(q)));
    $: {
        const live = new Set([...proposals.map(proposalKey), ...queue.map(queueKey)]);
        const kept = new Set([...decided].filter((k) => live.has(k)));
        if (kept.size !== decided.size) decided = kept;
    }

    async function decide(key, action, fn) {
        if (busy[key]) return;
        busy = { ...busy, [key]: action };
        try {
            await fn();
            decided = new Set([...decided, key]);
        } catch (e) {
            if (e.status === 409) {
                decided = new Set([...decided, key]);
                ctx.ui.toast({ message: $t('agents.approvals.alreadyDecided'), variant: 'info' });
            } else {
                ctx.ui.toast({ message: e.message, variant: 'danger' });
            }
        } finally {
            const { [key]: _, ...rest } = busy;
            busy = rest;
            onChanged();
        }
    }
</script>

<div class="approvals">
    <SectionTitle>{$t('agents.approvals.proposals')}</SectionTitle>
    {#if !visibleProposals.length}
        <EmptyState compact title={$t('agents.approvals.proposalsEmpty')} />
    {:else}
        {#each visibleProposals as item (item.id)}
            <Card title={item.kind === 'action' ? item.summary : $t(`agents.approvals.kind.${item.kind}`)}>
                {#if item.kind !== 'action'}
                    <Badge variant="warn">{$t('agents.approvals.afterPeerData')}</Badge>
                {/if}
                <PropertyGrid items={[
                    { key: $t('agents.field.target'), value: item.target === 'local' ? $t('agents.approvals.thisNode') : personLabel(names, item.peer) },
                    { key: $t('agents.field.capability'), value: item.capability },
                    ...(item.project_ref ? [{ key: $t('agents.field.project'), value: projectLabel(item.project_ref) }] : []),
                    ...(item.thread_id ? [{ key: $t('agents.field.thread'), value: item.thread_id }] : []),
                ]} />
                {#if item.question}
                    <CodeBlock code={item.question} />
                {/if}
                {#if item.kind === 'thread_open'}
                    <PropertyGrid items={[
                        { key: $t('agents.threads.participants'), value: (item.args?.participants ?? []).map(participantLabel).join(', ') },
                        { key: $t('agents.approvals.maxTurns'), value: String(item.args?.caps?.max_turns ?? '') },
                    ]} />
                {:else if item.kind === 'action' || Object.keys(item.args ?? {}).length}
                    <CodeBlock code={argsCode(item.args)} language="json" />
                {/if}
                <svelte:fragment slot="footer">
                    <Button variant="primary" loading={busy[proposalKey(item)] === 'approve'} disabled={!!busy[proposalKey(item)]} on:click={() => decide(proposalKey(item), 'approve', () => api.approveProposal(item.id))}>{$t('agents.approve')}</Button>
                    <Button variant="ghost" loading={busy[proposalKey(item)] === 'reject'} disabled={!!busy[proposalKey(item)]} on:click={() => decide(proposalKey(item), 'reject', () => api.rejectProposal(item.id))}>{$t('agents.reject')}</Button>
                </svelte:fragment>
            </Card>
        {/each}
    {/if}

    <SectionTitle>{$t('agents.approvals.peerRequests')}</SectionTitle>
    {#if !visibleQueue.length}
        <EmptyState compact title={$t('agents.approvals.queueEmpty')} />
    {:else}
        {#each visibleQueue as item (queueKey(item))}
            <Card title={item.capability}>
                {#if item.thread_id}<Badge variant="neutral">{$t('agents.approvals.fromThread')}</Badge>{/if}
                <PropertyGrid items={[
                    { key: $t('agents.field.from'), value: `${personLabel(names, item.sender)} (${item.sender})` },
                    { key: $t('agents.field.project'), value: projectLabel(item.project_ref) },
                    { key: $t('agents.field.capability'), value: item.capability },
                    ...(item.thread_id ? [{ key: $t('agents.field.thread'), value: item.thread_id }] : []),
                    { key: $t('agents.field.received'), value: item.created_at ? new Date(item.created_at).toLocaleString() : '' },
                ]} />
                <CodeBlock code={argsCode(item.args)} language="json" />
                <svelte:fragment slot="footer">
                    <Button variant="primary" loading={busy[queueKey(item)] === 'approve'} disabled={!!busy[queueKey(item)]} on:click={() => decide(queueKey(item), 'approve', () => api.approve(item))}>{$t('agents.approve')}</Button>
                    <Button variant="ghost" loading={busy[queueKey(item)] === 'reject'} disabled={!!busy[queueKey(item)]} on:click={() => decide(queueKey(item), 'reject', () => api.reject(item))}>{$t('agents.reject')}</Button>
                </svelte:fragment>
            </Card>
        {/each}
    {/if}
</div>

<style>
    .approvals {
        display: flex;
        flex-direction: column;
        gap: 0.75rem;
    }
</style>
