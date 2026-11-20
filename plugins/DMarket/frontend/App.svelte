<!-- DMarket buyer app: Split > Sidebar > Content, routed by local `active` state; physical goods live in DMarketGoods, not here. -->
<script>
    import { onMount } from 'svelte';
    import { scopedT } from '@dlabsos/i18n';
    import { Split, Sidebar, NavItem, Content, Badge, SectionTitle } from '@dlabsos/ui';
    import { createBuyerStore } from './store/market.svelte.js';
    import { provideDmarket } from './context.js';
    import UnlockSignerDialog from '@dlabsos/kernel/components/keyvault/UnlockSignerDialog.svelte';
    import Discover from './components/storefront/Discover.svelte';
    import Catalog from './components/storefront/Catalog.svelte';
    import ProductDetail from './components/storefront/ProductDetail.svelte';
    import MyOrders from './components/storefront/MyOrders.svelte';
    import MyLicenses from './components/storefront/MyLicenses.svelte';
    import PackagesPage from './components/packages/PackagesPage.svelte';

    export let ctx;

    const t = scopedT('dmarket');

    const store = createBuyerStore({ toast: (m) => ctx?.ui?.toast?.(m), apiBase: ctx.apiBase });
    provideDmarket({ ctx, store });

    onMount(() => {
        store.loadCatalog();
        store.loadOrders();
        store.loadLicenses();

        // drop the realtime subscription on close, or Echo listeners pile up on every reopen
        return () => store.destroy();
    });

    const NAV_SHOP = [
        { key: 'discover', label: 'nav.discover', icon: 'compass' },
        { key: 'catalog', label: 'nav.catalog', icon: 'layout-grid' },
    ];
    const NAV_MINE = [
        { key: 'orders', label: 'nav.orders', icon: 'mailbox' },
        { key: 'licenses', label: 'nav.licenses', icon: 'shield-check' },
        { key: 'packages', label: 'nav.packages', icon: 'package' },
    ];
    const TAB_LABEL = { discover: 'nav.discover', catalog: 'tab.catalog' };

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

    // offer chosen in ProductDetail -> buyer key passphrase (shared kernel dialog) -> submitOrder
    function handleOrder(event) {
        const offer = event.detail;
        const signer = { unlocked: false, unlocking: false };

        ctx.ui.dialog({
            title: $t('order.dialogTitle'),
            component: UnlockSignerDialog,
            props: {
                signer,
                description: $t('order.signerDescription', { offerId: offer.offer_id }),
                checkboxLabel: $t('order.rememberIdle'),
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

        <SectionTitle text={$t('section.shop')} />
        {#each NAV_SHOP as item (item.key)}
            <NavItem
                icon={item.icon}
                label={$t(item.label)}
                active={active === item.key}
                on:click={() => selectTab(item.key)}
            />
        {/each}

        <SectionTitle text={$t('section.mine')} />
        {#each NAV_MINE as item (item.key)}
            <NavItem
                icon={item.icon}
                label={$t(item.label)}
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
                backLabel={$t(TAB_LABEL[returnTab] ?? 'tab.catalog')}
                on:back={backFromProduct}
                on:order={handleOrder}
            />
        {:else if active === 'orders'}
            <MyOrders />
        {:else if active === 'licenses'}
            <MyLicenses />
        {:else if active === 'packages'}
            <PackagesPage />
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
