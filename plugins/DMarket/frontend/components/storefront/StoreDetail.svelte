<!-- StoreDetail — Etalase (Storefront) for a specific Store: Identity Hero, Stats, Category Tabs, Products Grid, and Publisher CTA for My Store. -->
<script>
    import { createEventDispatcher } from 'svelte';
    import {
        PageHeader, Stack, Grid, Card, Avatar, Badge, Button, StatTile,
        Tabs, EmptyState, Muted, StatusText, SectionTitle, Alert,
    } from '@dlabsos/ui';
    import { scopedT } from '@dlabsos/i18n';
    import { useDmarket } from '../../context.js';
    import { toStorefrontCard } from '../../lib/format.js';
    import ProductCard from './ProductCard.svelte';
    import StoreProfileDialog from './StoreProfileDialog.svelte';
    import BecomeResellerDialog from '../reseller/BecomeResellerDialog.svelte';

    let { storeData } = $props();

    const { ctx, store } = useDmarket();
    const t = scopedT('dmarket');
    const dispatch = createEventDispatcher();

    let category = $state('all');

    const currentStore = $derived(
        store.stores.find((s) => s.store_id === storeData.store_id) ?? storeData,
    );

    const storeCards = $derived(
        store.products
            .filter((entry) => {
                const pid = entry.product?.product_id;
                if (currentStore.product_ids?.includes(pid)) return true;
                const offer = entry.offers?.[0];
                if (currentStore.endpoint_id && offer?.seller_endpoint_id === currentStore.endpoint_id) return true;
                if (currentStore.cert_id && (offer?.seller_cert_id === currentStore.cert_id || entry.product?.publisher_cert_id === currentStore.cert_id)) return true;
                return false;
            })
            .map((entry) => toStorefrontCard(entry.product, entry.offers, store.apiBase))
            .filter(Boolean),
    );

    const CATEGORY_TABS = $derived([
        { value: 'all', label: $t('cat.all') },
        ...(currentStore.categories ?? []).map((c) => ({ value: c, label: c })),
    ]);

    const filteredCards = $derived(
        category === 'all' ? storeCards : storeCards.filter((c) => c.category === category),
    );

    function openProfileEdit() {
        ctx.ui.dialog({
            title: store.ownProfile ? $t('stores.editProfile') : $t('stores.createProfile'),
            component: StoreProfileDialog,
            props: { store },
        });
    }

    function openBecomeReseller() {
        ctx.ui.dialog({
            title: $t('reseller.applyTitle'),
            component: BecomeResellerDialog,
            props: { ctx, targetStore: currentStore },
        });
    }

    function trustLabel(s) {
        if (s.trust_tier === 'dlabs') return $t('stores.tierDlabs');
        if (s.trust_tier === 'verified') return $t('stores.tierVerified');
        if (s.trust_tier === 'trusted_contact') return $t('stores.tierTrusted');
        return $t('stores.tierCommunity');
    }
</script>

<PageHeader title={currentStore.display_name} nav canBack on:back={() => dispatch('back')} level={1}>
    <svelte:fragment slot="actions">
        {#if currentStore.is_own_store}
            <Button variant="secondary" icon="pencil" on:click={openProfileEdit}>
                {store.ownProfile ? $t('stores.editProfile') : $t('stores.createProfile')}
            </Button>
            <Button variant="primary" icon="upload-cloud" disabled={!store.ownProfile} on:click={() => dispatch('publishApp')}>
                {$t('stores.publishApp')}
            </Button>
        {:else if currentStore.endpoint_id}
            <Button variant="secondary" icon="refresh-cw" on:click={() => store.connectPeer(currentStore.endpoint_id)}>
                {$t('stores.syncStore')}
            </Button>
            <Button variant="primary" icon="badge-percent" on:click={openBecomeReseller}>
                {$t('reseller.become')}
            </Button>
        {/if}
    </svelte:fragment>
</PageHeader>

<Stack gap={4}>
    {#if currentStore.is_own_store && !store.ownProfile}
        <Alert variant="info" title={$t('stores.setupTitle')}>
            <div class="dm-alert-content">
                <span>{$t('stores.setupDesc')}</span>
                <Button variant="primary" on:click={openProfileEdit}>
                    {$t('stores.createProfile')}
                </Button>
            </div>
        </Alert>
    {/if}

    <Card>
        <Stack direction="row" align="center" gap={4}>
            <Avatar name={currentStore.display_name} size={56} />
            <div class="dm-store-hero">
                <div class="dm-store-title-row">
                    <h2>{currentStore.display_name}</h2>
                    {#if currentStore.is_own_store}
                        <Badge variant="accent" text={$t('stores.myStore')} />
                    {/if}
                    <Badge variant="neutral" text={trustLabel(currentStore)} />
                    <StatusText state={currentStore.online ? 'success' : 'neutral'} text={currentStore.online ? 'Online' : 'Offline'} />
                </div>
                {#if currentStore.description}
                    <Muted as="p" text={currentStore.description} />
                {/if}
                <div class="dm-store-id-row">
                    {#if currentStore.cert_id}
                        <Muted text={`Cert: ${currentStore.cert_id}`} />
                    {/if}
                    {#if currentStore.endpoint_id}
                        <Muted text={`Node: ${currentStore.endpoint_id.slice(0, 16)}…`} />
                    {/if}
                    {#if currentStore.contact_method}
                        <Muted text={currentStore.contact_method} />
                    {/if}
                </div>
            </div>
        </Stack>
    </Card>

    <Grid min="10rem" gap={3}>
        <StatTile label={$t('stores.statTotal')} value={String(storeCards.length)} />
        <StatTile label={$t('stores.statFree')} value={String(currentStore.free_count ?? 0)} />
        <StatTile label={$t('stores.statPaid')} value={String(currentStore.paid_count ?? 0)} />
        <StatTile label={$t('stores.statCategories')} value={String((currentStore.categories ?? []).length)} />
    </Grid>

    <SectionTitle text={$t('stores.showcase')} />

    {#if CATEGORY_TABS.length > 1}
        <Tabs tabs={CATEGORY_TABS} variant="pills" bind:active={category} />
    {/if}

    {#if filteredCards.length === 0}
        <EmptyState
            icon="store"
            title={$t('stores.noProductsTitle')}
            description={currentStore.is_own_store ? $t('stores.noProductsOwnDesc') : $t('stores.noProductsPeerDesc')}
        >
            <svelte:fragment slot="action">
                {#if currentStore.is_own_store}
                    <Button variant="primary" disabled={!store.ownProfile} on:click={() => dispatch('publishApp')}>
                        {$t('stores.publishApp')}
                    </Button>
                {:else if currentStore.endpoint_id}
                    <Button variant="secondary" on:click={() => store.connectPeer(currentStore.endpoint_id)}>
                        {$t('stores.syncStore')}
                    </Button>
                {/if}
            </svelte:fragment>
        </EmptyState>
    {:else}
        <Grid min="21rem" gap={3}>
            {#each filteredCards as card (card.id)}
                <ProductCard product={card} on:select={() => dispatch('selectProduct', card)} />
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
        .dm-store-hero {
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
        .dm-store-title-row h2 {
            margin: 0;
            font-size: var(--dlabsos-fs-xl);
        }
        .dm-store-id-row {
            display: flex;
            gap: var(--dlabsos-space-3);
            flex-wrap: wrap;
        }
    }
</style>
