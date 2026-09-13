<script>
    import { onMount } from 'svelte';
    import { EmptyState, Spinner, Table } from '@dlabsos/ui';

    import { createApi } from '../lib/packageApi.js';

    export let ctx;
    export let close;

    const api = createApi(ctx.apiBase);
    const t = ctx.t;

    let packages = [];
    let loading = true;
    let error = '';

    onMount(async () => {
        try {
            packages = (await api.packages()).packages.filter((p) => p.sendable);
        } catch (e) {
            error = e.message;
        } finally {
            loading = false;
        }
    });

    $: COLUMNS = [
        { key: 'name', label: $t('send.colName') },
        { key: 'type', label: $t('send.colType') },
        { key: 'version', label: $t('send.colVersion') },
    ];
</script>

{#if loading}
    <Spinner />
{:else if error}
    <p class="dcp-err">{error}</p>
{:else if packages.length === 0}
    <EmptyState title={$t('send.emptyTitle')} description={$t('send.emptyDescription')} />
{:else}
    <Table columns={COLUMNS} rows={packages}>
        <svelte:fragment slot="cell" let:row let:column>
            {#if column.key === 'name'}
                <button class="dcp-pick" type="button" on:click={() => close(row)}>{row.name}</button>
            {:else if column.key === 'type'}
                {row.type}
            {:else}
                {row.version ?? '—'}
            {/if}
        </svelte:fragment>
    </Table>
{/if}

<style>
    .dcp-pick {
        background: none;
        border: 0;
        padding: 0;
        color: var(--dlabsos-accent, inherit);
        font: inherit;
        cursor: pointer;
        text-align: left;
    }
    .dcp-err { color: var(--dlabsos-danger, #b91c1c); }
</style>
