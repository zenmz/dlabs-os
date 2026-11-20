<script>
    import { ListItem, Input, Button, Badge, EmptyState } from '@dlabsos/ui';

    export let ctx;
    export let api;
    export let repos = [];
    export let onChanged = () => {};

    const t = ctx.t;
    let drafts = {};
    let busy = {};

    const keyOf = (r) => `${r.project_ref.provider}/${r.project_ref.uid}/${r.project_ref.creator}`;
    $: for (const r of repos) {
        if (drafts[keyOf(r)] === undefined) drafts[keyOf(r)] = r.bound ?? r.suggested ?? '';
    }

    async function run(r, fn, done) {
        const key = keyOf(r);
        busy = { ...busy, [key]: true };
        try {
            await fn();
            ctx.ui.toast({ message: done, variant: 'success' });
        } catch (e) {
            ctx.ui.toast({ message: e.message, variant: 'danger' });
        } finally {
            busy = { ...busy, [key]: false };
            onChanged();
        }
    }
</script>

{#if !repos.length}
    <EmptyState title={$t('agents.repos.emptyTitle')} description={$t('agents.repos.emptyBody')} />
{:else}
    <div class="repos">
        {#each repos as r (keyOf(r))}
            <ListItem title={r.title || r.project_ref.uid} description={r.repo_hint ? $t('agents.repos.hint', { repo: r.repo_hint }) : $t('agents.repos.noHint')}>
                <svelte:fragment slot="trailing">
                    {#if r.bound}<Badge variant="success">{$t('agents.repos.bound')}</Badge>{:else if r.repo_hint}<Badge variant="warn">{$t('agents.repos.unconfirmed')}</Badge>{/if}
                </svelte:fragment>
            </ListItem>
            {#if r.repo_hint}
                <div class="repo-row">
                    <Input bind:value={drafts[keyOf(r)]} placeholder={$t('agents.repos.pathPlaceholder')} />
                    <Button variant="primary" loading={busy[keyOf(r)]} disabled={!drafts[keyOf(r)] || drafts[keyOf(r)] === r.bound}
                        on:click={() => run(r, () => api.bindRepo(r.project_ref, drafts[keyOf(r)]), $t('agents.repos.confirmed'))}>
                        {$t('agents.repos.confirm')}
                    </Button>
                    {#if r.bound}
                        <Button variant="ghost" disabled={busy[keyOf(r)]} on:click={() => run(r, () => api.unbindRepo(r.project_ref), $t('agents.repos.unbound'))}>
                            {$t('agents.repos.unbind')}
                        </Button>
                    {/if}
                </div>
            {/if}
        {/each}
    </div>
{/if}

<style>
    .repos {
        display: flex;
        flex-direction: column;
        gap: 0.4rem;
    }
    .repo-row {
        display: flex;
        gap: 0.5rem;
        align-items: center;
    }
</style>
