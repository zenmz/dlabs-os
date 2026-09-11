<!--
  Catalog — daftar produk storefront. Sejak gate G7b scope tak lagi terkunci ke
  aktivasi OS: semua produk yang katalognya lolos verifikasi tampil di sini,
  termasuk plugin/widget premium. Yang tak muncul tetap tak muncul — produk tanpa
  rantai cert sah tak pernah keluar dari `MarketStore`.
-->
<script>
    import { createEventDispatcher } from 'svelte';
    import { Grid, EmptyState } from '@dlabsos/ui';
    import { useDmarket } from '../../context.js';
    import { toStorefrontCard } from '../../lib/format.js';
    import ProductCard from './ProductCard.svelte';

    const { store } = useDmarket();

    const dispatch = createEventDispatcher();

    // Runes $derived: getter store.products ($state) supaya kartu ter-render
    // setelah loadCatalog() (memory feedback_svelte5-legacy-mode-reactivity).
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
            title="Katalog kosong"
            description={store.catalogSettling
                ? 'Ada objek katalog sedang menunggu verifikasi — coba lagi sesaat.'
                : 'Belum ada produk terverifikasi di katalog ini.'}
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
