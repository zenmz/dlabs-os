<script>
    import { ListItem, Badge, StatusDot, Spinner, EmptyState } from '@dlabsos/ui';
    import PeerText from './PeerText.svelte';
    import { personLabel, peerText } from './meshApi.js';

    export let ctx;
    export let names = {};
    export let requests = [];

    const t = ctx.t;
    const TONE = { answered: 'success', done: 'success', pending: 'neutral', pending_approval: 'warn', denied: 'danger', rejected: 'danger', failed: 'danger', unavailable: 'neutral', closed: 'neutral' };
    const DOT = { success: 'running', warn: 'warn', danger: 'stopped', neutral: 'neutral' };
</script>

{#if !requests.length}
    <EmptyState title={$t('agents.requests.emptyTitle')} description={$t('agents.requests.emptyBody')} />
{:else}
    <div class="requests">
        {#each requests as item (item.corr_id)}
            <ListItem
                title={`${personLabel(names, item.peer)} · ${item.capability}`}
                description={item.status === 'pending_approval' ? $t('agents.requests.waitsForOwner') : ''}
                meta={item.created_at ? new Date(item.created_at).toLocaleString() : ''}
            >
                <svelte:fragment slot="trailing">
                    {#if item.status === 'pending'}<Spinner />{:else}<StatusDot state={DOT[TONE[item.status] ?? 'neutral']} />{/if}
                    <Badge variant={TONE[item.status] ?? 'neutral'}>{$t(`agents.status.${item.status}`)}</Badge>
                    {#if item.reason}<Badge variant="neutral">{item.reason}</Badge>{/if}
                </svelte:fragment>
            </ListItem>
            {#if peerText(item.result)}
                <PeerText text={peerText(item.result)} label={$t('agents.peerData', { name: personLabel(names, item.peer) })} />
            {/if}
        {/each}
    </div>
{/if}

<style>
    .requests {
        display: flex;
        flex-direction: column;
        gap: 0.4rem;
    }
</style>
