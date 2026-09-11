<!--
  Following — barang dari penjual yang kamu ikuti.

  Inilah satu-satunya barang yang benar-benar TERSIMPAN di node ini: mengikuti =
  berlangganan feed penjual itu. Hasil pencarian tak masuk sini sampai kamu memilih
  mengikuti penjualnya.
-->
<script>
    import { Toolbar, Button, EmptyState } from '@dlabsos/ui';
    import { useDmarket } from '../../context.js';
    import GoodsCard from './GoodsCard.svelte';
    import OrderDialog from './OrderDialog.svelte';

    const { ctx, goods } = useDmarket();

    function order(listing) {
        ctx.ui.dialog({ title: 'Pesan Barang', component: OrderDialog, props: { listing, store: goods } });
    }

    async function unfollow(endpointId) {
        const ok = await ctx.ui.confirm({
            message: `Berhenti mengikuti ${endpointId.slice(0, 12)}… dan buang salinan barangnya dari node ini?`,
            confirmLabel: 'Berhenti mengikuti',
        });
        if (ok) goods.unfollow(endpointId, true);
    }
</script>

<div class="dm-following">
    <h2 class="dm-following-title">Penjual yang Diikuti</h2>

    <Toolbar>
        <span class="dm-following-count">{goods.following.length} penjual diikuti</span>
        <svelte:fragment slot="end">
            <Button variant="ghost" size="sm" icon="rotate-cw" iconOnly title="Muat ulang" on:click={() => goods.loadListings()} />
        </svelte:fragment>
    </Toolbar>

    {#if goods.following.length > 0}
        <div class="dm-following-list">
            {#each goods.following as endpointId (endpointId)}
                <div class="dm-following-row">
                    <span class="dm-following-id">{endpointId.slice(0, 20)}…</span>
                    {#if endpointId !== goods.selfEndpointId}
                        <Button variant="ghost" size="sm" on:click={() => unfollow(endpointId)}>Berhenti</Button>
                    {:else}
                        <span class="dm-following-self">dirimu sendiri</span>
                    {/if}
                </div>
            {/each}
        </div>
    {/if}

    {#if goods.followedListings.length === 0}
        <EmptyState
            icon="package"
            title="Belum ada barang tersimpan"
            description="Barang muncul di sini setelah kamu mengikuti penjualnya — temukan mereka lewat Cari Barang."
        />
    {:else}
        <div class="dm-following-grid">
            {#each goods.followedListings as listing (listing.content_hash)}
                <GoodsCard {listing} on:order={(e) => order(e.detail)} />
            {/each}
        </div>
    {/if}
</div>

<style>
    @layer dlabsos.components {
        .dm-following { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); height: 100%; }
        .dm-following-title { margin: 0; font-size: var(--dlabsos-fs-lg); }
        .dm-following-count { font-size: var(--dlabsos-fs-sm); color: var(--dlabsos-text-muted); }
        .dm-following-list { display: flex; flex-direction: column; gap: var(--dlabsos-space-1); }
        .dm-following-row { display: flex; align-items: center; justify-content: space-between; gap: var(--dlabsos-space-2); }
        .dm-following-id { font-family: var(--dlabsos-font-mono, monospace); font-size: var(--dlabsos-fs-sm); color: var(--dlabsos-text-muted); }
        .dm-following-self { font-size: var(--dlabsos-fs-sm); color: var(--dlabsos-text-muted); }
        .dm-following-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(18rem, 1fr)); gap: var(--dlabsos-space-3); overflow: auto; }
    }
</style>
