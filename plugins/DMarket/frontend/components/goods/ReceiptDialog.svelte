<!--
  ReceiptDialog — terbitkan kesaksian atas transaksi yang sudah berujung.

  Kesaksian baru berbobot penuh setelah lawan transaksi ikut menandatanganinya.
  Kalau ia tak menanggapi, kesaksianmu tetap tersimpan & tampil sebagai klaim —
  sistem tak bisa memaksa siapa pun mengakui, dan tak berpura-pura bisa.
-->
<script>
    import { Button, Input, Textarea, Select, Field } from '@dlabsos/ui';

    export let store;
    export let close;
    export let order;

    let outcome = order?.status === 'disputed' ? 'disputed' : 'completed';
    let rating = 5;
    let note = '';
    let passphrase = '';
    let submitting = false;

    $: valid = passphrase.trim().length >= 14;

    async function submit() {
        if (!valid || submitting) return;
        submitting = true;
        const created = await store.issueReceipt({
            order_id: order.order_id,
            outcome,
            rating: outcome === 'completed' ? Number(rating) : null,
            note: note || null,
            as: order.role,
            passphrase,
        });
        submitting = false;
        if (created) close(true);
    }
</script>

<div class="dm-receipt-form">
    <Field label="Hasil transaksi" forId="dm-r-outcome">
        <Select
            id="dm-r-outcome"
            bind:value={outcome}
            options={[
                { value: 'completed', label: 'Selesai' },
                { value: 'disputed', label: 'Bersengketa' },
                { value: 'cancelled', label: 'Batal' },
            ]}
        />
    </Field>

    {#if outcome === 'completed'}
        <Field label="Nilai (1–5)" forId="dm-r-rating">
            <Input id="dm-r-rating" type="number" min="1" max="5" bind:value={rating} />
        </Field>
    {/if}

    <Field label="Catatan" hint="dikirim privat; yang beredar hanya hash-nya" forId="dm-r-note">
        <Textarea id="dm-r-note" bind:value={note} rows={2} />
    </Field>

    <Field label="Passphrase key-mu" forId="dm-r-pass">
        <Input id="dm-r-pass" type="password" bind:value={passphrase} placeholder="••••••••••••••" />
    </Field>

    <p class="dm-receipt-hint">
        Bobotnya <strong>nol</strong> sampai lawan transaksi ikut menandatangani. Sampai itu ia tampil sebagai klaim sepihak —
        dan itu tak menurunkan skor siapa pun.
    </p>

    <div class="dm-receipt-actions">
        <Button type="button" on:click={() => close(false)}>Batal</Button>
        <Button type="submit" variant="primary" loading={submitting} disabled={!valid} on:click={submit}>Terbitkan kesaksian</Button>
    </div>
</div>

<style>
    @layer dlabsos.components {
        .dm-receipt-form { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); max-width: 24rem; }
        .dm-receipt-hint { margin: 0; font-size: var(--dlabsos-fs-sm); color: var(--dlabsos-text-muted); }
        .dm-receipt-actions { display: flex; justify-content: flex-end; gap: var(--dlabsos-space-2); margin-top: var(--dlabsos-space-2); }
    }
</style>
