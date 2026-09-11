<!--
  RootSignerList — repeater holder+passphrase(+konfirmasi) shared kernel,
  superset dari blok identik/mirip: OpsRequestDetail.svelte (~L103-117,
  holder+passphrase, min 1 baris),
  RootBootstrap.svelte (~L101-124, holder(label "key_id")+passphrase+konfirmasi,
  min 2 baris, plus field threshold di luar repeater).

  Bentuk baris object DISAMAKAN {holder, passphrase, confirm?} lintas
  pemakai — kalau host butuh nama field lain saat submit (mis. RootBootstrap
  kirim `key_id` ke backend), host yang mapping row.holder → key_id sendiri,
  bukan komponen ini yang menebak nama field backend.

  Field threshold (RootBootstrap) BUKAN bagian repeater (cuma 1 nilai per
  form, bukan per-baris) — host taruh lewat slot `actions-extra` di sebelah
  tombol tambah, sama posisi dgn markup asli.
-->
<script>
    import { Button, Input, Field } from '@dlabsos/ui';

    export let signers; // bind:signers dari host — array {holder, passphrase, confirm?}
    export let minRows = 1;
    export let withConfirm = false;
    export let holderLabel = 'holder';
    export let holderPlaceholder = 'laptop';
    export let passphraseHint = 'min 14 karakter / 5 kata diceware';
    export let idPrefix; // wajib — prefix id unik per pemakai, hindari tabrakan id lintas komponen di DOM
    export let addLabel = '+ Tambah Root Signer';

    function addRow() {
        signers = [...signers, withConfirm ? { holder: '', passphrase: '', confirm: '' } : { holder: '', passphrase: '' }];
    }

    function removeRow(idx) {
        signers = signers.filter((_, i) => i !== idx);
    }
</script>

<div class="dl-signer-list" class:dl-signer-list--confirm={withConfirm}>
    {#each signers as row, i (i)}
        <div class="dl-signer-row">
            <Field label={holderLabel} forId="{idPrefix}-holder-{i}">
                <Input id="{idPrefix}-holder-{i}" bind:value={row.holder} placeholder={holderPlaceholder} />
            </Field>
            <Field label="passphrase" forId="{idPrefix}-pass-{i}" hint={passphraseHint}>
                <Input id="{idPrefix}-pass-{i}" type="password" bind:value={row.passphrase} />
            </Field>
            {#if withConfirm}
                <Field label="konfirmasi" forId="{idPrefix}-confirm-{i}">
                    <Input id="{idPrefix}-confirm-{i}" type="password" bind:value={row.confirm} />
                </Field>
            {/if}
            {#if signers.length > minRows}
                <Button variant="ghost" on:click={() => removeRow(i)}>Hapus</Button>
            {/if}
        </div>
    {/each}
    <div class="dl-signer-actions">
        <Button variant="secondary" on:click={addRow}>{addLabel}</Button>
        <slot name="actions-extra" />
    </div>
</div>

<style>
    @layer dlabsos.components {
        .dl-signer-list { display: flex; flex-direction: column; gap: var(--dlabsos-space-2); }
        .dl-signer-row { display: grid; grid-template-columns: 1fr 2fr auto; gap: var(--dlabsos-space-2); align-items: end; }
        .dl-signer-list--confirm .dl-signer-row { grid-template-columns: 1fr 2fr 2fr auto; }
        .dl-signer-actions { display: flex; align-items: end; gap: var(--dlabsos-space-3); flex-wrap: wrap; }
    }
</style>
