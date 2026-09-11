<!--
  ContactDialog — pembeli mengirim alamat & kontak penerima.

  Langkah tersendiri, dan itu disengaja: kalau alamat terbang otomatis begitu penjual
  menekan "terima", pengungkapan data pribadi jadi dipicu aksi penjual dan pembeli tak
  sempat mundur setelah melihat harga finalnya.
-->
<script>
    import { Button, Input, Textarea, Field } from '@dlabsos/ui';

    export let store;
    export let close;
    export let order;
    export let notice = '';

    let recipientName = '';
    let phone = '';
    let address = '';
    let postal = '';
    let notes = '';
    let submitting = false;

    $: valid = recipientName.trim() && phone.trim() && address.trim();

    async function submit() {
        if (!valid || submitting) return;
        submitting = true;
        const updated = await store.sendContact(order.order_id, {
            recipient_name: recipientName,
            phone,
            address_lines: address.split('\n').map((l) => l.trim()).filter(Boolean),
            postal_code: postal || null,
            notes: notes || null,
        });
        submitting = false;
        if (updated) close(true);
    }
</script>

<div class="dm-contact-form">
    <Field label="Nama penerima" forId="dm-c-name">
        <Input id="dm-c-name" bind:value={recipientName} />
    </Field>

    <Field label="Nomor telepon" forId="dm-c-phone">
        <Input id="dm-c-phone" bind:value={phone} placeholder="0812…" />
    </Field>

    <Field label="Alamat" hint="satu baris per baris alamat" forId="dm-c-addr">
        <Textarea id="dm-c-addr" bind:value={address} rows={3} />
    </Field>

    <Field label="Kode pos" forId="dm-c-postal">
        <Input id="dm-c-postal" bind:value={postal} />
    </Field>

    <Field label="Catatan kurir" forId="dm-c-notes">
        <Input id="dm-c-notes" bind:value={notes} placeholder="titip satpam kalau tak ada orang" />
    </Field>

    <p class="dm-contact-warn">{notice}</p>

    <div class="dm-contact-actions">
        <Button type="button" on:click={() => close(false)}>Batal</Button>
        <Button type="submit" variant="primary" loading={submitting} disabled={!valid} on:click={submit}>Kirim alamat</Button>
    </div>
</div>

<style>
    @layer dlabsos.components {
        .dm-contact-form { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); max-width: 24rem; }
        .dm-contact-warn { margin: 0; font-size: var(--dlabsos-fs-sm); color: var(--dlabsos-text-muted); }
        .dm-contact-actions { display: flex; justify-content: flex-end; gap: var(--dlabsos-space-2); margin-top: var(--dlabsos-space-2); }
    }
</style>
