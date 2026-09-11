<!--
  Browse — pencarian barang ke peer tersambung (fan-out M2).

  Jawaban datang ASINKRON lewat `p2p:listen`, jadi layar ini mengirim query lalu
  menarik hasilnya berkala — bukan menunggu satu respons.

  Dua peringatan di bawah datang dari server dan WAJIB tetap tampil: hasil pencarian
  P2P tak pernah lengkap, dan kata kuncinya terbaca peer yang dilewatinya.
-->
<script>
    import { onDestroy } from 'svelte';
    import { Toolbar, Input, Button, EmptyState, Spinner } from '@dlabsos/ui';
    import { useDmarket } from '../../context.js';
    import GoodsCard from './GoodsCard.svelte';
    import OrderDialog from './OrderDialog.svelte';

    const { ctx, goods } = useDmarket();

    let terms = $state('');
    let polling = null;

    function stopPolling() {
        if (polling) clearInterval(polling);
        polling = null;
    }

    onDestroy(stopPolling);

    async function run() {
        if (!terms.trim()) return;
        const queryId = await goods.search(terms.trim());
        if (!queryId) return;

        // Jendela query di kernel 90 detik; menarik tiap 2 detik selama 30 detik
        // sudah menangkap jawaban yang realistis tanpa membebani apa pun.
        stopPolling();
        let ticks = 0;
        polling = setInterval(() => {
            goods.refreshSearchResults();
            if (++ticks >= 15) stopPolling();
        }, 2000);
    }

    function order(listing) {
        ctx.ui.dialog({ title: 'Pesan Barang', component: OrderDialog, props: { listing, store: goods } });
    }

    async function follow(listing) {
        await goods.follow(listing.seller_endpoint_id);
        goods.refreshSearchResults();
    }
</script>

<div class="dm-browse">
    <h2 class="dm-browse-title">Cari Barang</h2>

    <!-- Komponen runes-mode: atribut `onsubmit`, bukan direktif `on:submit`
     (+modifier) yang sudah deprecated di Svelte 5. -->
    <form class="dm-browse-search" onsubmit={(e) => { e.preventDefault(); run(); }}>
        <Toolbar>
            <Input bind:value={terms} placeholder="sapu ijuk" />
            <svelte:fragment slot="end">
                <Button type="submit" variant="primary" size="sm" disabled={!terms.trim() || goods.searching}>Cari</Button>
                {#if goods.searchQueryId}
                    <Button type="button" variant="ghost" size="sm" icon="rotate-cw" iconOnly title="Tarik hasil" on:click={() => goods.refreshSearchResults()} />
                {/if}
            </svelte:fragment>
        </Toolbar>
    </form>

    {#if goods.searchNotice}
        <div class="dm-browse-notice">
            <p>{goods.searchNotice.incomplete}</p>
            <p>{goods.searchNotice.privacy}</p>
        </div>
    {/if}

    {#if goods.searching}
        <Spinner />
    {:else if goods.searchResults.length === 0}
        <EmptyState
            icon="search"
            title={goods.searchQueryId ? 'Belum ada jawaban' : 'Cari barang di jaringanmu'}
            description={goods.searchQueryId
                ? 'Jawaban datang belakangan selama peer-nya tersambung. Tarik lagi sebentar kemudian.'
                : 'Pencarian dikirim ke kontak yang tersambung, lalu diteruskan satu tingkat lagi oleh mereka.'}
        />
    {:else}
        <div class="dm-browse-grid">
            {#each goods.searchResults as listing (listing.content_hash)}
                <GoodsCard {listing} showFollow on:order={(e) => order(e.detail)} on:follow={(e) => follow(e.detail)} />
            {/each}
        </div>
    {/if}
</div>

<style>
    @layer dlabsos.components {
        .dm-browse { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); height: 100%; }
        .dm-browse-title { margin: 0; font-size: var(--dlabsos-fs-lg); }
        /* margin:0 — sebagian UA stylesheet memberi <form> margin bawaan; nol-kan supaya layout tak geser. */
        .dm-browse-search { margin: 0; }
        .dm-browse-notice { display: flex; flex-direction: column; gap: var(--dlabsos-space-1); padding: var(--dlabsos-space-2); border: 1px solid var(--dlabsos-divider); border-radius: var(--dlabsos-radius-md); }
        .dm-browse-notice p { margin: 0; font-size: var(--dlabsos-fs-sm); color: var(--dlabsos-text-muted); }
        .dm-browse-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(18rem, 1fr)); gap: var(--dlabsos-space-3); overflow: auto; }
    }
</style>
