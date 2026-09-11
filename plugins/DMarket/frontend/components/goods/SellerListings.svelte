<!--
  SellerListings — "Lapak Saya": barang yang kamu jual.

  Menarik barang BUKAN menghapus: ia menerbitkan versi baru berstatus `retired`.
  Peer lain tak punya cara tahu sesuatu "hilang"; mereka hanya bisa menerima
  pernyataan baru yang ditandatangani.
-->
<script>
    import { Toolbar, Button, EmptyState } from '@dlabsos/ui';
    import { useDmarket } from '../../context.js';
    import UnlockSignerDialog from '@dlabsos/kernel/components/dmarket/UnlockSignerDialog.svelte';
    import GoodsCard from './GoodsCard.svelte';
    import PublishListingDialog from './PublishListingDialog.svelte';

    const { ctx, goods } = useDmarket();

    function publish(listing = null) {
        ctx.ui.dialog({
            title: listing ? 'Perbarui Barang' : 'Pasang Barang',
            component: PublishListingDialog,
            props: { listing, store: goods },
        });
    }

    async function retire(listing) {
        const ok = await ctx.ui.confirm({
            message: `Tarik "${listing.title}" dari peredaran? Ini menerbitkan versi baru berstatus ditarik — bukan menghapus.`,
            confirmLabel: 'Tarik',
        });
        if (!ok) return;

        // Passphrase lewat dialog shared kernel — tak ada `ctx.ui.prompt`, dan bikin
        // modal sendiri melanggar kontrak dialog plugin.
        const signer = { unlocked: false, unlocking: false };
        ctx.ui.dialog({
            title: 'Tarik Barang',
            component: UnlockSignerDialog,
            props: {
                signer,
                description: `Key merchant dipakai menandatangani penarikan "${listing.title}".`,
                onUnlock: async (passphrase) => {
                    signer.unlocking = true;
                    await goods.retireListing(listing.listing_id, passphrase);
                    signer.unlocking = false;
                },
            },
        });
    }
</script>

<div class="dm-lapak">
    <h2 class="dm-lapak-title">Lapak Saya</h2>

    <Toolbar>
        <span class="dm-lapak-count">{goods.myListings.length} barang aktif</span>
        <svelte:fragment slot="end">
            <Button variant="primary" size="sm" icon="plus" on:click={() => publish()}>Pasang barang</Button>
            <Button variant="ghost" size="sm" icon="rotate-cw" iconOnly title="Muat ulang" on:click={() => goods.loadListings()} />
        </svelte:fragment>
    </Toolbar>

    {#if goods.myListings.length === 0}
        <EmptyState
            icon="store"
            title="Lapakmu masih kosong"
            description="Pasang barang pertamamu — ia ditandatangani key merchant-mu dan menyebar ke pembeli yang mengikutimu."
        />
    {:else}
        <div class="dm-lapak-grid">
            {#each goods.myListings as listing (listing.content_hash)}
                <GoodsCard {listing} on:edit={(e) => publish(e.detail)} on:retire={(e) => retire(e.detail)} />
            {/each}
        </div>
    {/if}
</div>

<style>
    @layer dlabsos.components {
        .dm-lapak { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); height: 100%; }
        .dm-lapak-title { margin: 0; font-size: var(--dlabsos-fs-lg); }
        .dm-lapak-count { font-size: var(--dlabsos-fs-sm); color: var(--dlabsos-text-muted); }
        .dm-lapak-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(18rem, 1fr)); gap: var(--dlabsos-space-3); overflow: auto; }
    }
</style>
