<!-- DMarket App Store: native @dlabsos/ui Split > Sidebar (pill Search + NavItems + SidebarProfile) > Content. -->
<script>
    import { onMount } from 'svelte';
    import { scopedT } from '@dlabsos/i18n';
    import { Split, Sidebar, SidebarProfile, NavItem, Content, Input, SectionTitle } from '@dlabsos/ui';
    import { createBuyerStore } from './store/market.svelte.js';
    import { provideDmarket } from './context.js';
    import UnlockSignerDialog from '@dlabsos/kernel/components/keyvault/UnlockSignerDialog.svelte';
    import CreateBuyerKeyDialog from './components/storefront/CreateBuyerKeyDialog.svelte';
    import Discover from './components/storefront/Discover.svelte';
    import Catalog from './components/storefront/Catalog.svelte';
    import Stores from './components/storefront/Stores.svelte';
    import StoreDetail from './components/storefront/StoreDetail.svelte';
    import ProductDetail from './components/storefront/ProductDetail.svelte';
    import MyOrders from './components/storefront/MyOrders.svelte';
    import MyLicenses from './components/storefront/MyLicenses.svelte';
    import PackagesPage from './components/packages/PackagesPage.svelte';
    import SubmitAppPage from './components/developer/SubmitAppPage.svelte';
    import OrgWorkspace from './components/org/OrgWorkspace.svelte';
    import ResellerPage from './components/reseller/ResellerPage.svelte';

    let { ctx } = $props();

    const t = scopedT('dmarket');

    const store = createBuyerStore({ toast: (m) => ctx?.ui?.toast?.(m), apiBase: ctx.apiBase });
    provideDmarket({ ctx, store });

    onMount(() => {
        store.loadCatalog();
        store.loadStores();
        store.loadNearby();
        store.loadOrders();
        store.loadLicenses();

        return () => store.destroy();
    });

    const NAV_STORE = [
        { key: 'discover', label: 'nav.discover', icon: 'star' },
        { key: 'stores', label: 'nav.stores', icon: 'store' },
        { key: 'bundles', label: 'nav.bundles', icon: 'layers', category: 'bundles' },
        { key: 'develop', label: 'cat.development', icon: 'hammer', category: 'development' },
        { key: 'work', label: 'cat.productivity', icon: 'send', category: 'productivity' },
        { key: 'communicate', label: 'cat.communication', icon: 'message-circle', category: 'communication' },
        { key: 'catalog', label: 'nav.catalog', icon: 'layout-grid', category: 'all' },
        { key: 'packages', label: 'nav.packages', icon: 'download' },
    ];
    const NAV_ACCOUNT = [
        { key: 'orders', label: 'nav.orders', icon: 'mailbox' },
        { key: 'licenses', label: 'nav.licenses', icon: 'shield-check' },
        { key: 'organization', label: 'nav.organization', icon: 'building-2' },
        { key: 'reseller', label: 'nav.reseller', icon: 'badge-percent' },
        { key: 'submit', label: 'nav.submit', icon: 'upload-cloud' },
    ];
    const TAB_LABEL = {
        discover: 'nav.discover',
        catalog: 'nav.catalog',
        bundles: 'nav.bundles',
        develop: 'cat.development',
        work: 'cat.productivity',
        communicate: 'cat.communication',
    };

    let active = $state('discover');
    let returnTab = $state('discover');
    let selectedProduct = $state(null);
    let selectedStore = $state(null);
    let searchQuery = $state('');

    function selectTab(key) {
        active = key;
        selectedProduct = null;
        selectedStore = null;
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

    function openStore(storeObj) {
        if (!storeObj) return;
        selectedStore = storeObj;
        returnTab = active === 'store' ? returnTab : active;
        active = 'store';
    }

    function openStoreByProduct(product) {
        const match = store.stores.find((s) =>
            s.product_ids?.includes(product.id)
            || (product.assetPeer && s.endpoint_id === product.assetPeer),
        ) ?? store.stores[0];
        if (match) openStore(match);
    }

    function openStoreByEndpoint(endpointId) {
        const match = store.stores.find((s) => s.endpoint_id === endpointId || s.store_id === endpointId);
        if (match) openStore(match);
    }

    function backFromStore() {
        active = returnTab === 'store' ? 'stores' : returnTab;
        selectedStore = null;
    }

    function handleSearchInput() {
        if (searchQuery.trim() && active === 'discover') {
            active = 'catalog';
            selectedProduct = null;
        }
    }

    async function handleOrder(event) {
        const offer = event.detail;
        const signer = { unlocked: false, unlocking: false };

        if (!(await store.buyerKeyExists())) {
            ctx.ui.dialog({
                title: $t('buyerKey.title'),
                component: CreateBuyerKeyDialog,
                props: { store, onCreated: (passphrase) => store.submitOrder({ offerId: offer.offer_id, offerHash: offer.offer_hash, free: (offer.amount_minor ?? 0) === 0, requestedTermDays: offer.term_days ?? null, passphrase }) },
            });

            return;
        }

        ctx.ui.dialog({
            title: $t('order.dialogTitle'),
            component: UnlockSignerDialog,
            props: {
                signer,
                description: $t('order.signerDescription', { offerId: offer.offer_id }),
                checkboxLabel: $t('order.rememberIdle'),
                onUnlock: async (passphrase) => {
                    signer.unlocking = true;
                    await store.submitOrder({ offerId: offer.offer_id, offerHash: offer.offer_hash, free: (offer.amount_minor ?? 0) === 0, requestedTermDays: offer.term_days ?? null, passphrase });
                    signer.unlocking = false;
                },
            },
        });
    }

    const activeCategory = $derived(
        NAV_STORE.find((item) => item.key === active)?.category ?? 'all',
    );
    const isCatalogView = $derived(
        ['catalog', 'bundles', 'develop', 'work', 'communicate'].includes(active),
    );
</script>

<Split>
    <Sidebar key="dmarket">
        <svelte:fragment slot="header">
            <Input
                type="search"
                icon="search"
                bind:value={searchQuery}
                placeholder={$t('search.placeholder')}
                on:input={handleSearchInput}
            />
        </svelte:fragment>

        {#each NAV_STORE as item (item.key)}
            <NavItem
                icon={item.icon}
                label={$t(item.label)}
                active={active === item.key}
                on:click={() => selectTab(item.key)}
            />
        {/each}

        <div class="dlabsos-nav-gap"></div>
        <SectionTitle text={$t('section.mine')} />
        {#each NAV_ACCOUNT as item (item.key)}
            <NavItem
                icon={item.icon}
                label={$t(item.label)}
                active={active === item.key}
                on:click={() => selectTab(item.key)}
            />
        {/each}

        <div class="dm-sidebar-spacer"></div>
        <SidebarProfile
            title="DLabsOS Node"
            subtitle="P2P App Store"
            interactive
            on:click={() => selectTab('licenses')}
        />
    </Sidebar>

    <Content>
        {#if active === 'discover'}
            <Discover
                on:select={openProduct}
                on:openStore={(e) => openStoreByEndpoint(e.detail)}
                on:seeAll={() => selectTab('catalog')}
            />
        {:else if active === 'stores'}
            <Stores
                on:selectStore={(e) => openStore(e.detail)}
            />
        {:else if active === 'store' && selectedStore}
            <StoreDetail
                storeData={selectedStore}
                on:back={backFromStore}
                on:selectProduct={openProduct}
                on:publishApp={() => selectTab('submit')}
            />
        {:else if isCatalogView}
            <Catalog
                title={$t(TAB_LABEL[active] ?? 'nav.catalog')}
                search={searchQuery}
                initialCategory={activeCategory}
                on:select={openProduct}
            />
        {:else if active === 'product' && selectedProduct}
            <ProductDetail
                product={selectedProduct}
                backLabel={$t(TAB_LABEL[returnTab] ?? 'nav.catalog')}
                on:back={backFromProduct}
                on:select={openProduct}
                on:openStore={(e) => openStoreByProduct(e.detail)}
                on:order={handleOrder}
            />
        {:else if active === 'orders'}
            <MyOrders />
        {:else if active === 'licenses'}
            <MyLicenses />
        {:else if active === 'organization'}
            <OrgWorkspace />
        {:else if active === 'reseller'}
            <ResellerPage />
        {:else if active === 'packages'}
            <PackagesPage />
        {:else if active === 'submit'}
            <SubmitAppPage />
        {/if}
    </Content>
</Split>

<style>
    @layer dlabsos.components {
        .dm-sidebar-spacer {
            flex: 1 1 0;
            min-height: var(--dlabsos-space-3);
        }
    }
</style>
