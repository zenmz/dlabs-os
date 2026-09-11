<!--
  StepAuthority — wizard "Ajukan" langkah 2: product_scope, capabilities
  (CapabilityPicker, enum tertutup), quota, rentang berlaku. Pecahan dari
  RequestBasicsFields.svelte (lama, sudah dihapus).

  `showAuthority=false` dipakai cert_type=release-signer: tipe itu tak mengenal
  capabilities maupun quota (capability `package.release` implisit di payload
  ReleaseSignerCert), jadi yang tersisa cuma scope + masa berlaku.
-->
<script>
    import { Input, Field, Checkbox, DateRangePicker } from '@dlabsos/ui';
    import CapabilityPicker from './CapabilityPicker.svelte';

    export let productScope;
    export let capabilities; // array string
    export let capabilityOptions = [];
    export let quota;
    export let fromDate;
    export let toDate;
    export let neverExpires;
    export let showAuthority = true;
</script>

<Field label="product_scope (pisah koma)" forId="dmo-scope" hint="kosongkan/`*` = berlaku untuk semua produk">
    <Input id="dmo-scope" bind:value={productScope} placeholder="*" />
</Field>

{#if showAuthority}
    <Field label="capabilities">
        <CapabilityPicker bind:value={capabilities} options={capabilityOptions} />
    </Field>
{/if}

<div class="dmo-row">
    {#if showAuthority}
        <div class="dmo-quota">
            <Field label="quota" forId="dmo-quota" hint="kosong = unlimited">
                <Input id="dmo-quota" type="number" bind:value={quota} />
            </Field>
        </div>
    {/if}
    <!-- Checkbox never-expire ditaruh DI BAWAH date picker, bukan sejajar di
         kanannya: dia yang mematikan field itu, jadi secara visual harus
         terbaca sebagai opsi milik "Berlaku", bukan kontrol lepas. -->
    <div class="dmo-validity">
        <Field label="Berlaku dari — sampai" forId="dmo-dates">
            <DateRangePicker bind:from={fromDate} bind:to={toDate} disabled={neverExpires} />
        </Field>
        <Checkbox bind:checked={neverExpires} label="Tidak pernah kedaluwarsa" />
    </div>
</div>

<style>
    @layer dlabsos.components {
        .dmo-row { display: flex; align-items: flex-start; gap: var(--dlabsos-space-4); flex-wrap: wrap; }
        /* Angka pendek — jangan diberi input selebar kolom teks. */
        .dmo-quota { width: 9rem; flex-shrink: 0; }
        .dmo-validity { display: flex; flex-direction: column; gap: var(--dlabsos-space-2); }
    }
</style>
