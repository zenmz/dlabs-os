<!--
  StepIdentity — wizard "Ajukan" langkah 1: cert_type + cert_id + catatan
  pemohon. Pecahan dari RequestBasicsFields.svelte (lama, sudah dihapus).

  cert_type dipilih di langkah PERTAMA karena ia yang menentukan bentuk langkah
  berikutnya (kewenangan vs ketentuan reseller vs tak ada sama sekali).
-->
<script>
    import { Input, Field, Select } from '@dlabsos/ui';

    export let certType;
    export let certId;
    export let holderLabel;
    export let certTypeOptions = [];

    const LABELS = {
        'operational-signer': 'Operational Signer',
        reseller: 'Reseller',
        'release-signer': 'Release Signer',
    };

    $: options = certTypeOptions.map((value) => ({ value, label: LABELS[value] ?? value }));
</script>

<div class="dmo-row">
    <Field label="cert_type" forId="dmo-certtype" required>
        <Select id="dmo-certtype" bind:value={certType} {options} />
    </Field>
    <Field label="cert_id" forId="dmo-certid" required>
        <Input id="dmo-certid" bind:value={certId} placeholder="#OSC-10" />
    </Field>
    <Field label="Catatan pemohon (opsional)" forId="dmo-label">
        <Input id="dmo-label" bind:value={holderLabel} placeholder="laptop kerja, dst" />
    </Field>
</div>

<style>
    @layer dlabsos.components {
        .dmo-row { display: flex; align-items: end; gap: var(--dlabsos-space-3); flex-wrap: wrap; }
    }
</style>
