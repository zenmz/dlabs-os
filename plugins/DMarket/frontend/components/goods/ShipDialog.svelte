<!--
  ShipDialog — penjual menandai barang dikirim.

  Resi OPSIONAL: mewajibkannya akan mengecualikan antar-sendiri dan COD, justru
  transaksi lingkaran-kenal yang paling cocok untuk pasar ini.
-->
<script>
    import { Button, Input, Field } from '@dlabsos/ui';

    export let store;
    export let close;
    export let order;

    let carrier = '';
    let tracking = '';
    let etaDays = '';
    let passphrase = '';
    let submitting = false;

    $: valid = passphrase.trim().length >= 14;

    async function submit() {
        if (!valid || submitting) return;
        submitting = true;
        const updated = await store.shipOrder(order.order_id, {
            carrier: carrier || null,
            tracking_ref: tracking || null,
            eta_days: etaDays ? Number(etaDays) : null,
            passphrase,
        });
        submitting = false;
        if (updated) close(true);
    }
</script>

<div class="dm-ship-form">
    <Field label="Kurir (opsional)" forId="dm-s-carrier">
        <Input id="dm-s-carrier" bind:value={carrier} placeholder="JNE / antar sendiri" />
    </Field>

    <Field label="Nomor resi (opsional)" hint="kosongkan kalau diantar sendiri atau COD" forId="dm-s-track">
        <Input id="dm-s-track" bind:value={tracking} />
    </Field>

    <Field label="Perkiraan sampai (hari)" forId="dm-s-eta">
        <Input id="dm-s-eta" type="number" min="1" bind:value={etaDays} />
    </Field>

    <Field label="Passphrase key merchant" forId="dm-s-pass">
        <Input id="dm-s-pass" type="password" bind:value={passphrase} placeholder="••••••••••••••" />
    </Field>

    <p class="dm-ship-hint">
        Hanya <strong>pembeli</strong> yang bisa menyatakan barang diterima — itu bukan tombol yang kamu punya.
    </p>

    <div class="dm-ship-actions">
        <Button type="button" on:click={() => close(false)}>Batal</Button>
        <Button type="submit" variant="primary" loading={submitting} disabled={!valid} on:click={submit}>Tandai dikirim</Button>
    </div>
</div>

<style>
    @layer dlabsos.components {
        .dm-ship-form { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); max-width: 24rem; }
        .dm-ship-hint { margin: 0; font-size: var(--dlabsos-fs-sm); color: var(--dlabsos-text-muted); }
        .dm-ship-actions { display: flex; justify-content: flex-end; gap: var(--dlabsos-space-2); margin-top: var(--dlabsos-space-2); }
    }
</style>
