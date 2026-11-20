<!-- Storefront product list: every product whose catalog passed verification, including premium plugins/widgets. -->
<script>
    import { createEventDispatcher } from 'svelte';
    import { Grid, EmptyState } from '@dlabsos/ui';
    import { scopedT } from '@dlabsos/i18n';
    import { useDmarket } from '../../context.js';
    import { toStorefrontCard } from '../../lib/format.js';
    import ProductCard from './ProductCard.svelte';

    const { store } = useDmarket();
    const t = scopedT('dmarket');

    const dispatch = createEventDispatcher();

    // $derived so cards re-render after loadCatalog(); legacy `$:` does not track the store's rune getters
    const cards = $derived(
        store.products
            .map((entry) => toStorefrontCard(entry.product, entry.offers))
            .filter(Boolean),
    );

    function select(card) {
        dispatch('select', card);
    }
</script>

<div class="dm-catalog">
    {#if cards.length > 0}
        <Grid min="16rem" gap={3}>
            {#each cards as card (card.id)}
                <ProductCard product={card} on:select={() => select(card)} />
            {/each}
        </Grid>
    {:else}
        <EmptyState
            icon="package-search"
            title={$t('catalog.emptyTitle')}
            description={store.catalogSettling
                ? $t('catalog.settling')
                : $t('catalog.none')}
        />
    {/if}
</div>

<style>
    @layer dlabsos.components {
        .dm-catalog {
            display: flex;
            flex-direction: column;
            gap: var(--dlabsos-space-4);
        }
    }
</style>
