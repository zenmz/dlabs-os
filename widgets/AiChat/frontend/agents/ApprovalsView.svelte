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

    const projectLabel = (ref) => (ref ? `${ref.provider}/${ref.uid}` : '');
    const argsCode = (args) => JSON.stringify(args ?? {}, null, 2);

    async function decide(key, fn) {
        if (busy[key]) return;
        busy = { ...busy, [key]: true };
        try {
            await fn();
        } catch (e) {
            ctx.ui.toast({ message: e.message, variant: 'danger' });
        } finally {
            busy = { ...busy, [key]: false };
            onChanged();
        }
    }
</script>

<div class="approvals">
    <SectionTitle>{$t('agents.approvals.proposals')}</SectionTitle>
    {#if !proposals.length}
        <EmptyState compact title={$t('agents.approvals.proposalsEmpty')} />
    {:else}
        {#each proposals as item (item.id)}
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
                        { key: $t('agents.threads.participants'), value: (item.args?.participants ?? []).join(', ') },
                        { key: $t('agents.approvals.maxTurns'), value: String(item.args?.caps?.max_turns ?? '') },
                    ]} />
                {:else if item.kind === 'action' || Object.keys(item.args ?? {}).length}
                    <CodeBlock code={argsCode(item.args)} language="json" />
                {/if}
                <svelte:fragment slot="footer">
                    <Button variant="primary" loading={busy[item.id]} on:click={() => decide(item.id, () => api.approveProposal(item.id))}>{$t('agents.approve')}</Button>
                    <Button variant="ghost" disabled={busy[item.id]} on:click={() => decide(item.id, () => api.rejectProposal(item.id))}>{$t('agents.reject')}</Button>
                </svelte:fragment>
            </Card>
        {/each}
    {/if}

    <SectionTitle>{$t('agents.approvals.peerRequests')}</SectionTitle>
    {#if !queue.length}
        <EmptyState compact title={$t('agents.approvals.queueEmpty')} />
    {:else}
        {#each queue as item (item.sender + item.corr_id)}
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
                    <Button variant="primary" loading={busy[item.corr_id]} on:click={() => decide(item.corr_id, () => api.approve(item))}>{$t('agents.approve')}</Button>
                    <Button variant="ghost" disabled={busy[item.corr_id]} on:click={() => decide(item.corr_id, () => api.reject(item))}>{$t('agents.reject')}</Button>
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
