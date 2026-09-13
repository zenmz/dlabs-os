<script>
    // Wadah kosong untuk kartu yang disumbang paket LAIN. DChat tak pernah tahu apa isinya:
    // kernel yang memvalidasi `kind`, menggerbangi lisensi penyumbangnya, dan me-mount-nya.
    import { onDestroy } from 'svelte';
    import { mountCard, unmountCard } from '@dlabsos/kernel/desktop/cardLoader.js';
    import { useDchat } from '../context.js';

    let { card } = $props();

    const { ctx, chat } = useDchat();

    let el = $state(null);
    // Penyumbang tak terpasang / tak berlisensi bukan galat render — barisnya tetap ada,
    // isinya yang jadi keterangan. Kartu yang melempar akan menjatuhkan seluruh pesan.
    let gagal = $state(null);

    $effect(() => {
        const node = el;
        if (!node) return;

        let hidup = true;
        mountCard(node, {
            kind: card.kind,
            ref: card.ref,
            windowId: ctx?.windowId,
            sendCard: (peer, c) => chat.sendCard(peer, c),
        }).then((r) => {
            if (hidup && !r.ok) gagal = r;
        });

        return () => {
            hidup = false;
            unmountCard(node);
        };
    });

    onDestroy(() => {
        if (el) unmountCard(el);
    });
</script>

<div class="dcv-card" bind:this={el}></div>

{#if gagal}
    <div class="dcv-card-absent">
        {gagal.reason === 'license'
            ? `Kartu dari paket "${gagal.slug}" butuh lisensi yang belum aktif di sini.`
            : `Kartu dari paket "${gagal.slug ?? card.kind}" tak bisa ditampilkan — paketnya tidak terpasang di sini.`}
    </div>
{/if}

<style>
    .dcv-card:empty { display: none; }
    .dcv-card-absent {
        font-size: 12px;
        color: var(--dlabsos-text-muted);
        font-style: italic;
    }
</style>
