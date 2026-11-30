<!-- Stores — Store Directory: My Store (with profile setup/edit & Publish CTA) + DLabs & P2P Stores. -->
<script>
    import { createEventDispatcher, onMount } from 'svelte';
    import {
        PageHeader, Stack, Grid, Card, Avatar, Badge, Button, Input, Tabs,
        Muted, EmptyState, Alert, StatusDot, SectionTitle,
    } from '@dlabsos/ui';
    import { scopedT } from '@dlabsos/i18n';
    import { useDmarket } from '../../context.js';
    import StoreProfileDialog from './StoreProfileDialog.svelte';

    const { ctx, store } = useDmarket();
    const t = scopedT('dmarket');
    const dispatch = createEventDispatcher();

    let search = $state('');
    let tierFilter = $state('all');

    onMount(() => {
        if (store.stores.length === 0) store.loadStores();
    });

    const FILTER_TABS = $derived([
        { value: 'all', label: $t('stores.filterAll') },
        { value: 'verified', label: $t('stores.filterVerified') },
        { value: 'online', label: $t('stores.filterOnline') },
    ]);

    const filteredStores = $derived(
        store.stores.filter((s) => {
            if (tierFilter === 'verified' && !['dlabs', 'verified'].includes(s.trust_tier)) return false;
            if (tierFilter === 'online' && !s.online) return false;
            if (search.trim()) {
                const q = search.trim().toLowerCase();
                return s.display_name.toLowerCase().includes(q)
                    || (s.cert_id ?? '').toLowerCase().includes(q)
                    || (s.endpoint_id ?? '').toLowerCase().includes(q);
            }
            return true;
        }),
    );

    function trustLabel(s) {
        if (s.trust_tier === 'dlabs') return $t('stores.tierDlabs');
        if (s.trust_tier === 'verified') return $t('stores.tierVerified');
        if (s.trust_tier === 'trusted_contact') return $t('stores.tierTrusted');
        return $t('stores.tierCommunity');
    }

    function trustVariant(s) {
        if (s.trust_tier === 'dlabs' || s.trust_tier === 'verified') return 'accent';
        if (s.trust_tier === 'trusted_contact') return 'neutral';
        return 'warn';
    }

    function openProfileSetup() {
        ctx.ui.dialog({
            title: store.ownProfile ? $t('stores.editProfile') : $t('stores.createProfile'),
            component: StoreProfileDialog,
            props: { store },
        });
    }
</script>

<PageHeader title={$t('nav.stores')} nav={false} level={1}>
    <svelte:fragment slot="actions">
        <Input variant="pill" icon="search" bind:value={search} placeholder={$t('stores.search')} />
        <Button variant="secondary" icon="rotate-cw" iconOnly on:click={() => store.loadStores()} />
    </svelte:fragment>
</PageHeader>

<Stack gap={4}>
    {#if !store.ownProfile}
        <Alert variant="info" title={$t('stores.setupTitle')}>
            <div class="dm-alert-content">
                <span>{$t('stores.setupDesc')}</span>
                <Button variant="primary" on:click={openProfileSetup}>
                    {$t('stores.createProfile')}
                </Button>
            </div>
        </Alert>
    {/if}

    <Tabs tabs={FILTER_TABS} variant="pills" bind:active={tierFilter} />

    {#if filteredStores.length === 0}
        <EmptyState icon="store" title={$t('stores.emptyTitle')} description={$t('stores.emptyDesc')} />
    {:else}
        <Grid min="21rem" gap={4}>
            {#each filteredStores as s (s.store_id)}
                <Card clickable on:click={() => dispatch('selectStore', s)}>
                    <Stack gap={3}>
                        <div class="dm-store-head">
                            <Avatar name={s.display_name} size={40} />
                            <div class="dm-store-meta">
                                <div class="dm-store-title-row">
                                    <strong>{s.display_name}</strong>
                                    {#if s.is_own_store}
                                        <Badge variant="accent" text={$t('stores.myStore')} />
                                    {/if}
                                </div>
                                <div class="dm-store-sub">
                                    <Badge variant={trustVariant(s)} text={trustLabel(s)} />
                                    <StatusDot state={s.online ? 'success' : 'neutral'} />
                                    <Muted text={$t('stores.appCount', { n: s.product_count })} />
                                </div>
                            </div>
                        </div>

                        {#if s.description}
                            <Muted as="p" text={s.description} />
                        {:else if s.is_own_store && !s.has_profile}
                            <Muted as="p" text={$t('stores.noProfileHint')} />
                        {:else if s.endpoint_id}
                            <Muted text={`${s.endpoint_id.slice(0, 16)}…`} />
                        {/if}
                    </Stack>
                </Card>
            {/each}
        </Grid>
    {/if}
</Stack>

<style>
    @layer dlabsos.components {
        .dm-alert-content {
            display: flex;
            align-items: center;
            justify-content: space-between;
            gap: var(--dlabsos-space-3);
            flex-wrap: wrap;
        }
        .dm-store-head {
            display: flex;
            align-items: center;
            gap: var(--dlabsos-space-3);
        }
        .dm-store-meta {
            flex: 1;
            min-width: 0;
            display: flex;
            flex-direction: column;
            gap: var(--dlabsos-space-1);
        }
        .dm-store-title-row {
            display: flex;
            align-items: center;
            gap: var(--dlabsos-space-2);
            flex-wrap: wrap;
        }
        .dm-store-sub {
            display: flex;
            align-items: center;
            gap: var(--dlabsos-space-2);
            flex-wrap: wrap;
        }
    }
</style>
