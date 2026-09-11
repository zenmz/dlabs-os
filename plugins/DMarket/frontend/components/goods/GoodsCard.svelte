<!--
  GoodsCard — satu barang di daftar/hasil pencarian.

  Aturan tampilan yang WAJIB dipatuhi (52-marketplace/00-listing-and-seller.md §5):
  barang di sini **self-signed** — DILARANG diberi penanda yang bisa dikira badge
  terverifikasi. Karena itu tak ada centang, tak ada perisai, tak ada warna
  "aman"; yang ada cuma keterangan datar siapa penjualnya dan apa yang jaringanmu
  katakan tentang dia.
-->
<script>
    import { Card, Button, Badge } from '@dlabsos/ui';
    import { createEventDispatcher } from 'svelte';

    export let listing;
    export let showFollow = false;

    const dispatch = createEventDispatcher();

    $: reputation = listing.seller_reputation ?? {};
    $: price = `${listing.currency} ${Number(listing.amount_minor ?? 0).toLocaleString('id-ID')}`;
    $: stockLabel = { available: 'Tersedia', limited: 'Terbatas', out: 'Habis' }[listing.stock_hint] ?? listing.stock_hint;
</script>

<Card>
    <div class="dm-gc">
        <div class="dm-gc-head">
            <span class="dm-gc-title">{listing.title}</span>
            <span class="dm-gc-price">{price}</span>
        </div>

        {#if listing.description}
            <p class="dm-gc-desc">{listing.description}</p>
        {/if}

        <div class="dm-gc-meta">
            <span>{listing.category}</span>
            <span>·</span>
            <span>{stockLabel}</span>
            {#if listing.shipping_regions?.length}
                <span>·</span>
                <span>kirim ke {listing.shipping_regions.join(', ')}</span>
            {/if}
        </div>

        <div class="dm-gc-seller">
            <span class="dm-gc-seller-id">penjual {listing.seller_endpoint_id?.slice(0, 12)}…</span>
            {#if reputation.score !== null && reputation.score !== undefined}
                <span class="dm-gc-rep">skor {reputation.score > 0 ? '+' : ''}{reputation.score.toFixed(2)} · {reputation.full} kesaksian</span>
            {:else}
                <span class="dm-gc-rep">belum ada kesaksian</span>
            {/if}
            {#if listing.is_mine}
                <Badge text="barangmu" />
            {/if}
        </div>

        <p class="dm-gc-note">
            Barang ini ditandatangani penjualnya sendiri, tanpa pemeriksaan pihak mana pun.
        </p>

        <div class="dm-gc-actions">
            {#if showFollow && !listing.following_seller && !listing.is_mine}
                <Button variant="secondary" size="sm" on:click={() => dispatch('follow', listing)}>Ikuti penjual</Button>
            {/if}
            {#if listing.is_mine}
                <Button variant="ghost" size="sm" on:click={() => dispatch('edit', listing)}>Perbarui</Button>
                <Button variant="ghost" size="sm" on:click={() => dispatch('retire', listing)}>Tarik</Button>
            {:else}
                <Button variant="primary" size="sm" on:click={() => dispatch('order', listing)}>Pesan</Button>
            {/if}
        </div>
    </div>
</Card>

<style>
    @layer dlabsos.components {
        .dm-gc { display: flex; flex-direction: column; gap: var(--dlabsos-space-2); }
        .dm-gc-head { display: flex; justify-content: space-between; gap: var(--dlabsos-space-2); align-items: baseline; }
        .dm-gc-title { font-weight: 700; color: var(--dlabsos-text); }
        .dm-gc-price { font-variant-numeric: tabular-nums; color: var(--dlabsos-text); }
        .dm-gc-desc { margin: 0; font-size: var(--dlabsos-fs-sm); color: var(--dlabsos-text-muted); }
        .dm-gc-meta,
        .dm-gc-seller { display: flex; flex-wrap: wrap; gap: var(--dlabsos-space-1); font-size: var(--dlabsos-fs-sm); color: var(--dlabsos-text-muted); align-items: center; }
        .dm-gc-seller-id { font-family: var(--dlabsos-font-mono, monospace); }
        .dm-gc-note { margin: 0; font-size: var(--dlabsos-fs-xs, 0.75rem); color: var(--dlabsos-text-muted); }
        .dm-gc-actions { display: flex; justify-content: flex-end; gap: var(--dlabsos-space-2); }
    }
</style>
