<!--
  DMarketReseller — shell portal milik reseller (plugin terpisah dari DMarket
  Buyer & panel admin). Split > Sidebar > Content, routing internal via state
  lokal `active`. StatusBar cuma 1 pill signer (reseller hanya punya 1 signer,
  beda dari Admin).

  Halaman "Jual" ada karena tanpa VendorOffer terverifikasi, kotak order tak
  akan pernah terisi — buyer hanya bisa memesan dari offer di MarketStore.
-->
<script>
    import { onMount } from 'svelte';
    import { Split, Sidebar, NavItem, Content, Badge, SectionTitle } from '@dlabsos/ui';
    import { createResellerStore } from './store/reseller.svelte.js';
    import { provideDmarketReseller } from './context.js';
    import UnlockResellerSignerDialog from './components/reseller/UnlockResellerSignerDialog.svelte';
    import RequestResellerCertDialog from './components/reseller/RequestResellerCertDialog.svelte';
    import DashboardPage from './components/reseller/DashboardPage.svelte';
    import OrderInbox from './components/reseller/OrderInbox.svelte';
    import OffersPage from './components/reseller/OffersPage.svelte';
    import QuotaPage from './components/reseller/QuotaPage.svelte';
    import CustomersLicenses from './components/reseller/CustomersLicenses.svelte';
    import SettingsPage from './components/reseller/SettingsPage.svelte';

    // RUNES: lihat catatan sama di dmarket-reseller-admin/App.svelte — sebagai komponen legacy,
    // pil status signer di StatusBar di-untrack compiler sehingga beku di keadaan awal.
    let { ctx } = $props();

    const reseller = createResellerStore({ toast: (m) => ctx?.ui?.toast?.(m), apiBase: ctx.apiBase });
    provideDmarketReseller({ ctx, reseller });

    const NAV_MAIN = [
        { key: 'dashboard', label: 'Dashboard', icon: 'house' },
        { key: 'orders', label: 'Kotak Order', icon: 'mailbox' },
        { key: 'offers', label: 'Jual (Offer)', icon: 'tag' },
        { key: 'quota', label: 'Kuota', icon: 'gauge' },
        { key: 'customers', label: 'Pelanggan & Lisensi', icon: 'shield-check' },
    ];

    let active = $state('dashboard');

    onMount(() => reseller.load());

    function navigate(event) {
        active = event.detail;
    }

    function openUnlock() {
        ctx?.ui?.dialog({ component: UnlockResellerSignerDialog, props: { reseller } });
    }

    // Reseller cuma punya SATU signer (beda dari Admin), jadi satu pil saja.
    $effect(() => {
        const s = reseller.signer;
        ctx.window.setStatus({
            left: [{
                text: `⚿ signer ${s.unlocked ? 'unlocked' : 'locked'}${s.certId ? ` · ${s.certId}` : ''}`,
                tone: s.unlocked ? 'success' : 'muted',
                onClick: s.unlocked ? undefined : openUnlock,
            }],
        });
    });

    async function openRequestCert() {
        const diajukan = await ctx?.ui?.dialog({ component: RequestResellerCertDialog, props: { reseller } });
        // Cert belum terbit (menunggu Root Council), tapi status/kuota bisa
        // berubah begitu antreannya diproses — muat ulang supaya panel tak
        // memampang keadaan basi.
        if (diajukan) reseller.load();
    }
</script>

<Split>
    <Sidebar key="dmarket-reseller">
        <div class="dmr-mode-row">
            <Badge variant="accent" text="Reseller" />
        </div>
        {#each NAV_MAIN as item (item.key)}
            <NavItem icon={item.icon} label={item.label} active={active === item.key} on:click={() => (active = item.key)} />
        {/each}

        <SectionTitle text="" />
        <NavItem icon="settings" label="Setelan" active={active === 'settings'} on:click={() => (active = 'settings')} />
    </Sidebar>

    <Content>
        {#if active === 'dashboard'}
            <DashboardPage on:navigate={navigate} on:unlock={openUnlock} />
        {:else if active === 'orders'}
            <OrderInbox />
        {:else if active === 'offers'}
            <OffersPage />
        {:else if active === 'quota'}
            <QuotaPage />
        {:else if active === 'customers'}
            <CustomersLicenses />
        {:else if active === 'settings'}
            <SettingsPage on:unlock={openUnlock} on:requestcert={openRequestCert} />
        {/if}
    </Content>
</Split>

<style>
    @layer dlabsos.components {
        .dmr-mode-row {
            padding: 0 var(--dlabsos-space-2) var(--dlabsos-space-2);
        }
    }
</style>
