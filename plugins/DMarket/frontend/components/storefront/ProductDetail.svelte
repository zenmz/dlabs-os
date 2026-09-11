<!--
  ProductDetail — detail satu produk + daftar offer yang bisa dipesan. Tombol
  "Ajukan Order" per offer dispatch event `order` (offer) ke App.svelte, yang
  membuka dialog passphrase key buyer lalu memanggil store.submitOrder()
  (POST app/Plugins/DMarket → OrderService::submit, MENGGANTIKAN mock lama).
-->
<script>
    import { createEventDispatcher } from 'svelte';
    import { Breadcrumb, Badge, Muted, Avatar, Button, EmptyState, resolveIcon } from '@dlabsos/ui';
    import { useDmarket } from '../../context.js';
    import { formatOfferPrice, offerPriceType } from '../../lib/format.js';

    // RUNES: sebagai komponen legacy, `{#each store.offersFor(…) …}` di-untrack compiler (store dari
    // context, bukan prop) → daftar offer beku pada keadaan saat detail dibuka, padahal offer
    // dimuat/di-refresh async setelahnya.
    //
    // `offersFor(product.id)` dan bukan `store.offers`: sejak katalog jamak, offer
    // yang tampil harus milik produk yang sedang dibuka — bukan offer aktivasi OS.
    let { product, backLabel = 'Katalog' } = $props();

    const { store } = useDmarket();

    const dispatch = createEventDispatcher();

    const IconCmp = $derived(resolveIcon(product.icon));

    function goBack() {
        dispatch('back');
    }

    function order(offer) {
        dispatch('order', offer);
    }
</script>

<div class="dm-detail">
    <Breadcrumb
        items={[{ label: backLabel, id: 'back' }, { label: product.name }]}
        on:navigate={goBack}
    />

    <div class="dm-detail-hero">
        <div class="dm-detail-icon">
            <svelte:component this={IconCmp} size={48} strokeWidth={1.4} />
        </div>
        <div class="dm-detail-main">
            <div class="dm-detail-title-row">
                <h1>{product.name}</h1>
                {#if product.badge}<Badge variant="accent" text={product.badge} />{/if}
            </div>
            <Muted as="p" text={product.tagline} />
            <div class="dm-detail-vendor">
                <Avatar name={product.vendor} size={20} />
                <span>{product.vendor}</span>
                {#if product.vendorVerified}<Badge variant="accent" text="Verified" />{/if}
            </div>
        </div>
    </div>

    <p class="dm-detail-desc">{product.description}</p>

    <div class="dm-detail-offers">
        <h2 class="dm-detail-offers-title">Pilihan Beli</h2>
        {#if store.offersFor(product.id).length === 0}
            <EmptyState icon="tag" title="Belum ada offer" description="Belum ada penjual menerbitkan offer untuk produk ini." />
        {:else}
            {#each store.offersFor(product.id) as offer (offer.offer_id)}
                <div class="dm-offer-row">
                    <div class="dm-offer-info">
                        <span class="dm-offer-price">{formatOfferPrice(offer)}</span>
                        <Muted text={offerPriceType(offer) === 'subscription' ? `Langganan ${offer.term_days ?? '?'} hari` : 'Lifetime'} />
                        {#if offer.note}<Muted as="p" text={offer.note} />{/if}
                    </div>
                    <Button variant="primary" on:click={() => order(offer)}>Ajukan Order</Button>
                </div>
            {/each}
        {/if}
    </div>
</div>

<style>
    @layer dlabsos.components {
        .dm-detail {
            display: flex;
            flex-direction: column;
            gap: var(--dlabsos-space-4);
            max-width: 42rem;
        }
        .dm-detail-hero {
            display: flex;
            align-items: flex-start;
            gap: var(--dlabsos-space-4);
        }
        .dm-detail-icon {
            flex: 0 0 auto;
            width: 4rem;
            height: 4rem;
            border-radius: var(--dlabsos-radius-lg);
            background: rgb(var(--dlabsos-blue-rgb) / 0.12);
            color: var(--dlabsos-blue);
            display: flex;
            align-items: center;
            justify-content: center;
        }
        .dm-detail-main {
            flex: 1;
            min-width: 0;
        }
        .dm-detail-title-row {
            display: flex;
            align-items: center;
            gap: var(--dlabsos-space-2);
        }
        .dm-detail-title-row h1 {
            margin: 0;
            font-size: var(--dlabsos-fs-xl);
        }
        .dm-detail-vendor {
            display: flex;
            align-items: center;
            gap: var(--dlabsos-space-1);
            margin-top: var(--dlabsos-space-2);
            font-size: var(--dlabsos-fs-sm);
            color: var(--dlabsos-text-muted);
        }
        .dm-detail-desc {
            line-height: 1.6;
        }
        .dm-detail-offers {
            display: flex;
            flex-direction: column;
            gap: var(--dlabsos-space-3);
        }
        .dm-detail-offers-title {
            margin: 0;
            font-size: var(--dlabsos-fs-md);
        }
        .dm-offer-row {
            display: flex;
            align-items: center;
            justify-content: space-between;
            gap: var(--dlabsos-space-3);
            padding: var(--dlabsos-space-3);
            border: 1px solid var(--dlabsos-divider);
            border-radius: var(--dlabsos-radius-md);
        }
        .dm-offer-price {
            font-size: var(--dlabsos-fs-lg);
            font-weight: 700;
        }
    }
</style>
