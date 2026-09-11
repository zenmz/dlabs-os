<!--
  DisputeDialog — buka atau tanggapi sengketa.

  Yang TIDAK dilakukan layar ini, dan tak akan pernah: menahan dana (tak ada dana yang
  lewat sistem ini), membatalkan pesanan, atau menentukan siapa yang benar.
-->
<script>
    import { Button, Textarea, Select, Input, Field } from '@dlabsos/ui';

    export let store;
    export let close;
    export let order;
    export let respond = false;
    export let notice = '';

    let reason = 'tidak-sampai';
    let note = '';
    let passphrase = '';
    let submitting = false;

    $: valid = passphrase.trim().length >= 14;

    async function submit() {
        if (!valid || submitting) return;
        submitting = true;
        const updated = await store.openDispute(order.order_id, {
            as: order.role,
            reason_code: reason,
            note: note || null,
            respond,
            passphrase,
        });
        submitting = false;
        if (updated) close(true);
    }
</script>

<div class="dm-dispute-form">
    <Field label="Alasan" forId="dm-d-reason">
        <Select
            id="dm-d-reason"
            bind:value={reason}
            options={[
                { value: 'tidak-sampai', label: 'Barang tidak sampai' },
                { value: 'tidak-sesuai', label: 'Barang tidak sesuai' },
                { value: 'rusak', label: 'Barang rusak' },
                { value: 'lainnya', label: 'Lainnya' },
            ]}
        />
    </Field>

    <Field label="Keterangan" hint="dikirim privat ke lawan transaksi; objek sengketa hanya membawa hash-nya" forId="dm-d-note">
        <Textarea id="dm-d-note" bind:value={note} rows={3} />
    </Field>

    <Field label="Passphrase key-mu" forId="dm-d-pass">
        <Input id="dm-d-pass" type="password" bind:value={passphrase} placeholder="••••••••••••••" />
    </Field>

    <p class="dm-dispute-warn">{notice}</p>

    <div class="dm-dispute-actions">
        <Button type="button" on:click={() => close(false)}>Batal</Button>
        <Button type="submit" variant="primary" loading={submitting} disabled={!valid} on:click={submit}>
            {respond ? 'Kirim tanggapan' : 'Catat sengketa'}
        </Button>
    </div>
</div>

<style>
    @layer dlabsos.components {
        .dm-dispute-form { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); max-width: 24rem; }
        .dm-dispute-warn { margin: 0; font-size: var(--dlabsos-fs-sm); color: var(--dlabsos-text-muted); }
        .dm-dispute-actions { display: flex; justify-content: flex-end; gap: var(--dlabsos-space-2); margin-top: var(--dlabsos-space-2); }
    }
</style>
