<!--
  DMarket — shell storefront mode Buyer. Split > Sidebar > Content, routing
  internal via state lokal `active`. Tersambung ke app/Plugins/DMarket nyata
  (MarketStore/OrderService) — scope pembelian TERKUNCI ke aktivasi OS
  `dlabsos-core` (mode Reseller/Admin belum ada, pill "Buyer" statis).
-->
<script>
    import { onMount } from 'svelte';
    import { Split, Sidebar, NavItem, Content, Badge, SectionTitle } from '@dlabsos/ui';
    import { createBuyerStore } from './store/market.svelte.js';
    import { createGoodsStore } from './store/goods.svelte.js';
    import { provideDmarket } from './context.js';
    import UnlockSignerDialog from '@dlabsos/kernel/components/dmarket/UnlockSignerDialog.svelte';
    import Discover from './components/storefront/Discover.svelte';
    import Catalog from './components/storefront/Catalog.svelte';
    import ProductDetail from './components/storefront/ProductDetail.svelte';
    import MyOrders from './components/storefront/MyOrders.svelte';
    import MyLicenses from './components/storefront/MyLicenses.svelte';
    import PackagesPage from './components/packages/PackagesPage.svelte';
    import Browse from './components/goods/Browse.svelte';
    import Following from './components/goods/Following.svelte';
    import GoodsOrders from './components/goods/GoodsOrders.svelte';
    import SellerListings from './components/goods/SellerListings.svelte';
    import Reputation from './components/goods/Reputation.svelte';

    export let ctx;

    const store = createBuyerStore({ toast: (m) => ctx?.ui?.toast?.(m), apiBase: ctx.apiBase });
    // Store BARANG terpisah dari store lisensi dengan sengaja: aturan dua vertikal
    // berbeda tajam (self-signed vs cert-berantai, serah-terima vs entitlement), dan
    // satu store untuk dua-duanya melahirkan cabang `if (vertical)` di tempat salah.
    const goods = createGoodsStore({ toast: (m) => ctx?.ui?.toast?.(m), apiBase: ctx.apiBase });
    provideDmarket({ ctx, store, goods });

    onMount(() => {
        store.loadCatalog();
        store.loadOrders();
        store.loadLicenses();
        goods.loadListings();
        goods.loadOrders();
        goods.loadReceipts();

        // Lepas langganan realtime saat window ditutup — tanpa ini listener
        // Echo menumpuk tiap kali window DMarket dibuka ulang.
        return () => store.destroy();
    });

    const NAV_SHOP = [
        { key: 'discover', label: 'Discover', icon: 'compass' },
        { key: 'catalog', label: 'Kategori', icon: 'layout-grid' },
    ];
    const NAV_MINE = [
        { key: 'orders', label: 'Pesanan Saya', icon: 'mailbox' },
        { key: 'licenses', label: 'Lisensi Saya', icon: 'shield-check' },
        { key: 'packages', label: 'Paket', icon: 'package' },
    ];
    // Vertikal barang fisik (M1–M4). "Lapak" & "Pesanan Masuk" = sisi penjual —
    // di aplikasi ini kamu memang bisa dua-duanya.
    const NAV_GOODS = [
        { key: 'goods-browse', label: 'Cari Barang', icon: 'search' },
        { key: 'goods-following', label: 'Diikuti', icon: 'users' },
        { key: 'goods-orders', label: 'Pesanan Barang', icon: 'shopping-bag' },
        { key: 'goods-shop', label: 'Lapak Saya', icon: 'store' },
        { key: 'goods-incoming', label: 'Pesanan Masuk', icon: 'inbox' },
        { key: 'goods-reputation', label: 'Reputasi', icon: 'scroll-text' },
    ];

    const TAB_LABEL = { discover: 'Discover', catalog: 'Katalog' };

    let active = 'discover';
    let returnTab = 'discover';
    let selectedProduct = null;

    function selectTab(key) {
        active = key;
        selectedProduct = null;
    }

    function openProduct(event) {
        selectedProduct = event.detail;
        returnTab = active === 'product' ? returnTab : active;
        active = 'product';
    }

    function backFromProduct() {
        active = returnTab;
        selectedProduct = null;
    }

    // Offer dipilih di ProductDetail -> minta passphrase key buyer (reuse dialog
    // shared kernel, bukan bikin dialog sendiri) -> submitOrder ke OrderService.
    function handleOrder(event) {
        const offer = event.detail;
        const signer = { unlocked: false, unlocking: false };

        ctx.ui.dialog({
            title: 'Ajukan Order',
            component: UnlockSignerDialog,
            props: {
                signer,
                description: `Key buyer dipakai menandatangani order ${offer.offer_id}.`,
                checkboxLabel: 'Ingat sampai idle 15 menit',
                onUnlock: async (passphrase) => {
                    signer.unlocking = true;
                    await store.submitOrder({ offerId: offer.offer_id, passphrase });
                    signer.unlocking = false;
                },
            },
        });
    }
</script>

<Split>
    <Sidebar key="dmarket">
        <div class="dm-mode-row">
            <Badge variant="accent" text="Buyer" />
        </div>

        <SectionTitle text="Belanja" />
        {#each NAV_SHOP as item (item.key)}
            <NavItem
                icon={item.icon}
                label={item.label}
                active={active === item.key}
                on:click={() => selectTab(item.key)}
            />
        {/each}

        <SectionTitle text="Milik Saya" />
        {#each NAV_MINE as item (item.key)}
            <NavItem
                icon={item.icon}
                label={item.label}
                active={active === item.key}
                on:click={() => selectTab(item.key)}
            />
        {/each}

        <!--
          Bagian BARANG sengaja dipisah tegas dari bagian lisensi di atas: yang di
          atas berantai ke root DLabs & berujung entitlement, yang di bawah
          self-signed antar peer & berujung serah-terima. Meleburkan keduanya di satu
          daftar akan membuat pemakai mengira jaminannya sama.
        -->
        <SectionTitle text="Barang (P2P)" />
        {#each NAV_GOODS as item (item.key)}
            <NavItem
                icon={item.icon}
                label={item.label}
                active={active === item.key}
                on:click={() => selectTab(item.key)}
            />
        {/each}
    </Sidebar>

    <Content>
        {#if active === 'discover'}
            <Discover on:select={openProduct} />
        {:else if active === 'catalog'}
            <Catalog on:select={openProduct} />
        {:else if active === 'product' && selectedProduct}
            <ProductDetail
                product={selectedProduct}
                backLabel={TAB_LABEL[returnTab] ?? 'Katalog'}
                on:back={backFromProduct}
                on:order={handleOrder}
            />
        {:else if active === 'orders'}
            <MyOrders />
        {:else if active === 'licenses'}
            <MyLicenses />
        {:else if active === 'packages'}
            <PackagesPage />
        {:else if active === 'goods-browse'}
            <Browse />
        {:else if active === 'goods-following'}
            <Following />
        {:else if active === 'goods-orders'}
            <GoodsOrders side="buyer" />
        {:else if active === 'goods-shop'}
            <SellerListings />
        {:else if active === 'goods-incoming'}
            <GoodsOrders side="seller" />
        {:else if active === 'goods-reputation'}
            <Reputation />
        {/if}
    </Content>
</Split>

<style>
    @layer dlabsos.components {
        .dm-mode-row {
            padding: 0 var(--dlabsos-space-2) var(--dlabsos-space-2);
        }
    }
</style>
