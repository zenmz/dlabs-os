<!-- App Store Catalog & Category view: native PageHeader + Stack + Tabs variant="pills" + compact App Store Grid. -->
<script>
    import { createEventDispatcher } from 'svelte';
    import { PageHeader, Stack, Grid, EmptyState, Tabs } from '@dlabsos/ui';
    import { scopedT } from '@dlabsos/i18n';
    import { useDmarket } from '../../context.js';
    import { toStorefrontCard } from '../../lib/format.js';
    import ProductCard from './ProductCard.svelte';

    let { title = '', search = '', initialCategory = 'all' } = $props();

    const { store } = useDmarket();
    const t = scopedT('dmarket');
    const dispatch = createEventDispatcher();

    let category = $state(initialCategory);

    $effect(() => {
        category = initialCategory;
    });

    const CATEGORY_TABS = $derived([
        { id: 'all', label: $t('cat.all') },
        { id: 'bundles', label: $t('cat.bundles') },
        { id: 'development', label: $t('cat.development') },
        { id: 'productivity', label: $t('cat.productivity') },
        { id: 'communication', label: $t('cat.communication') },
        { id: 'utilities', label: $t('cat.utilities') },
        { id: 'operations', label: $t('cat.operations') },
        { id: 'system', label: $t('cat.system') },
    ]);

    const allCards = $derived(
        store.products
            .map((entry) => toStorefrontCard(entry.product, entry.offers, store.apiBase))
            .filter(Boolean),
    );

    const filteredCards = $derived(
        allCards.filter((card) => {
            const matchCat = category === 'all' || card.category === category;
            const q = search.trim().toLowerCase();
            const matchQuery = !q
                || card.name.toLowerCase().includes(q)
                || card.tagline.toLowerCase().includes(q)
                || card.id.toLowerCase().includes(q);

            return matchCat && matchQuery;
        }),
    );

    function select(card) {
        dispatch('select', card);
    }
</script>

<PageHeader title={title || $t('nav.catalog')} nav={false} level={1} />

<Stack gap={4}>
    <Tabs variant="pills" items={CATEGORY_TABS} active={category} on:change={(e) => (category = e.detail)} />

    {#if filteredCards.length > 0}
        <Grid min="21rem" gap={3}>
            {#each filteredCards as card (card.id)}
                <ProductCard product={card} compact on:select={() => select(card)} />
            {/each}
        </Grid>
    {:else}
        <EmptyState
            icon="package-search"
            title={$t('catalog.emptyTitle')}
            description={store.catalogSettling ? $t('catalog.settling') : $t('catalog.none')}
        />
    {/if}
</Stack>
