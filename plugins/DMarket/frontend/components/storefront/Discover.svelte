<!--
  Discover — halaman utama storefront. Scope pembelian TERKUNCI ke aktivasi OS
  `dlabsos-core` (app/Plugins/DMarket) — satu hero card, bukan lagi carousel/rail
  multi-produk (belum ada produk lain dijual lewat storefront ini).
-->
<script>
    import { createEventDispatcher } from 'svelte';
    import { Badge, Muted, EmptyState, resolveIcon } from '@dlabsos/ui';
    import { useDmarket } from '../../context.js';
    import { toStorefrontCard } from '../../lib/format.js';

    const { store } = useDmarket();

    const dispatch = createEventDispatcher();

    // Runes $derived: getter store.product/store.offers ($state) supaya kartu
    // ter-render setelah loadCatalog() (legacy $: tak melacak getter runes store —
    // memory feedback_svelte5-legacy-mode-reactivity).
    const card = $derived(toStorefrontCard(store.product, store.offers));
    const IconCmp = $derived(card ? resolveIcon(card.icon) : null);

    function select() {
        if (card) dispatch('select', card);
    }
</script>

<div class="dm-discover">
    {#if store.loadingCatalog}
        <EmptyState icon="loader" title="Memuat katalog…" description="Mengambil produk dari MarketStore." />
    {:else if !card}
        <EmptyState
            icon="package-search"
            title="Belum ada produk terverifikasi"
            description={store.catalogSettling
                ? 'Ada objek katalog sedang menunggu verifikasi (cert/binding belum catch-up) — coba lagi sesaat.'
                : 'Operational admin belum menerbitkan aktivasi dlabsos-core ke katalog ini.'}
        />
    {:else}
        <button type="button" class="dm-hero" on:click={select}>
            <div class="dm-hero-icon">
                <svelte:component this={IconCmp} size={40} strokeWidth={1.4} />
            </div>
            <div class="dm-hero-text">
                <Badge variant="accent" text={card.badge ?? 'Featured'} />
                <h2>{card.name}</h2>
                <Muted as="p" text={card.tagline} />
            </div>
        </button>
    {/if}
</div>

<style>
    @layer dlabsos.components {
        .dm-discover {
            display: flex;
            flex-direction: column;
            gap: var(--dlabsos-space-6);
        }
        .dm-hero {
            display: flex;
            align-items: center;
            gap: var(--dlabsos-space-5);
            width: 100%;
            padding: var(--dlabsos-space-6);
            border: none;
            border-radius: var(--dlabsos-radius-lg);
            background: linear-gradient(135deg, rgb(var(--dlabsos-blue-rgb) / 0.16), rgb(var(--dlabsos-blue-rgb) / 0.04));
            cursor: pointer;
            text-align: left;
        }
        .dm-hero-icon {
            flex: 0 0 auto;
            width: 4.5rem;
            height: 4.5rem;
            border-radius: var(--dlabsos-radius-lg);
            background: var(--dlabsos-panel-bg);
            color: var(--dlabsos-blue);
            display: flex;
            align-items: center;
            justify-content: center;
            box-shadow: var(--dlabsos-shadow-sm);
        }
        .dm-hero-text h2 {
            margin: var(--dlabsos-space-2) 0 var(--dlabsos-space-1);
            font-size: var(--dlabsos-fs-xl);
        }
    }
</style>
