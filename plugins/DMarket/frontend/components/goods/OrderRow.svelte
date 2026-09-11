<!--
  OrderRow — satu pesanan barang fisik beserta aksinya.

  Aksi yang boleh muncul datang dari server (`allowed`), bukan ditebak di sini:
  state machine-nya milik backend, dan menebaknya di UI cepat atau lambat
  melahirkan tombol yang menjanjikan sesuatu yang akan ditolak.

  Alamat TIDAK ditampilkan begitu saja — hanya komitmennya. Isinya baru ditarik
  kalau pemakainya benar-benar meminta.
-->
<script>
    import { Button, Badge } from '@dlabsos/ui';
    import { createEventDispatcher } from 'svelte';

    export let order;
    export let store;

    const dispatch = createEventDispatcher();

    let revealed = null;

    const STATUS_LABEL = {
        submitted: 'Menunggu penjual',
        accepted: 'Diterima penjual',
        payment_reported: 'Pembayaran dilaporkan',
        shipped: 'Dikirim',
        received: 'Diterima pembeli',
        disputed: 'Bersengketa',
        rejected: 'Ditolak',
        cancelled: 'Dibatalkan',
        expired: 'Kedaluwarsa',
    };

    $: accepted = order.accepted ?? null;
    $: shipment = order.fulfillment?.shipment ?? null;
    $: disputes = order.fulfillment?.disputes ?? [];
    $: total = accepted ? Number(accepted.item_minor) + Number(accepted.shipping_minor) : null;

    async function reveal() {
        revealed = await store.revealContact(order.order_id);
    }
</script>

<div class="dm-or">
    <div class="dm-or-head">
        <span class="dm-or-id">{order.order_id.slice(0, 8)}…</span>
        <Badge text={STATUS_LABEL[order.status] ?? order.status} />
        <span class="dm-or-role">{order.role === 'buyer' ? 'kamu membeli' : 'kamu menjual'}</span>
    </div>

    <div class="dm-or-meta">
        <span>lawan {order.counterparty_endpoint_id?.slice(0, 12)}…</span>
        {#if accepted}
            <span>·</span>
            <span>
                barang {accepted.currency} {Number(accepted.item_minor).toLocaleString('id-ID')}
                + ongkir {Number(accepted.shipping_minor).toLocaleString('id-ID')}
                = <strong>{Number(total).toLocaleString('id-ID')}</strong>
            </span>
        {/if}
    </div>

    {#if accepted?.payment_instructions}
        <p class="dm-or-instr">Instruksi bayar: {accepted.payment_instructions}</p>
    {/if}

    {#if shipment}
        <p class="dm-or-ship">
            Dikirim {shipment.carrier ?? 'tanpa kurir'} {shipment.tracking_ref ?? '(tanpa resi)'}
            · komitmen alamat {shipment.contact_hash?.slice(0, 12)}…
        </p>
    {/if}

    {#if order.contact?.present}
        <div class="dm-or-contact">
            <span>alamat tersimpan · komitmen {order.contact.hash?.slice(0, 12)}…</span>
            {#if revealed}
                <span class="dm-or-contact-detail">
                    {revealed.recipient_name} · {revealed.phone} · {revealed.address_lines.join(', ')}
                </span>
            {:else}
                <Button variant="ghost" size="sm" on:click={reveal}>Tampilkan alamat</Button>
            {/if}
        </div>
    {/if}

    {#each disputes as note}
        <p class="dm-or-dispute">sengketa {note.kind} oleh {note.by_role} — {note.reason_code}</p>
    {/each}

    <div class="dm-or-actions">
        {#if order.allowed?.contact}
            <Button variant="primary" size="sm" on:click={() => dispatch('contact', order)}>Kirim alamat</Button>
        {/if}
        {#if order.allowed?.report_payment}
            <Button variant="secondary" size="sm" on:click={() => dispatch('pay', order)}>Lapor bayar</Button>
        {/if}
        {#if order.allowed?.accept}
            <Button variant="primary" size="sm" on:click={() => dispatch('accept', order)}>Terima pesanan</Button>
        {/if}
        {#if order.allowed?.ship}
            <Button variant="primary" size="sm" on:click={() => dispatch('ship', order)}>Tandai dikirim</Button>
        {/if}
        {#if order.allowed?.received}
            <Button variant="primary" size="sm" on:click={() => dispatch('received', order)}>Barang diterima</Button>
        {/if}
        {#if order.allowed?.issue_receipt}
            <Button variant="secondary" size="sm" on:click={() => dispatch('receipt', order)}>Beri kesaksian</Button>
        {/if}
        {#if order.allowed?.dispute}
            <Button variant="ghost" size="sm" on:click={() => dispatch('dispute', order)}>Sengketa</Button>
        {:else if order.allowed?.respond_dispute}
            <Button variant="ghost" size="sm" on:click={() => dispatch('respond', order)}>Tanggapi sengketa</Button>
        {/if}
    </div>
</div>

<style>
    @layer dlabsos.components {
        .dm-or { display: flex; flex-direction: column; gap: var(--dlabsos-space-2); padding: var(--dlabsos-space-3); border: 1px solid var(--dlabsos-divider); border-radius: var(--dlabsos-radius-md); }
        .dm-or-head { display: flex; align-items: center; gap: var(--dlabsos-space-2); }
        .dm-or-id { font-family: var(--dlabsos-font-mono, monospace); font-weight: 700; color: var(--dlabsos-text); }
        .dm-or-role,
        .dm-or-meta,
        .dm-or-instr,
        .dm-or-ship,
        .dm-or-contact,
        .dm-or-dispute { font-size: var(--dlabsos-fs-sm); color: var(--dlabsos-text-muted); margin: 0; }
        .dm-or-meta { display: flex; flex-wrap: wrap; gap: var(--dlabsos-space-1); }
        .dm-or-contact { display: flex; align-items: center; gap: var(--dlabsos-space-2); flex-wrap: wrap; }
        .dm-or-contact-detail { color: var(--dlabsos-text); }
        .dm-or-actions { display: flex; flex-wrap: wrap; justify-content: flex-end; gap: var(--dlabsos-space-2); }
    }
</style>
