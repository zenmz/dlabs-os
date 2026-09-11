<!--
  StepResellerTerms — wizard "Ajukan" langkah 2 untuk cert_type=reseller:
  ketentuan delegasi (kind yang boleh dijual, kuota dasar, batas masa
  langganan, hash perjanjian) + rentang berlaku.

  Ditulis runes: RequestForm sudah runes-mode dan komponen legacy yang membaca
  context store di dalamnya bisa beku ([[feedback_svelte5-legacy-mode-reactivity]]).

  allowed_kinds jadi checkbox, bukan input teks pisah-koma seperti versi lama —
  daftarnya enum tertutup di server (`CertFieldSpec::LICENSE_KINDS`), jadi
  mengetiknya bebas hanya melahirkan 422 yang bisa dicegah.
-->
<script>
    import { Input, Field, Checkbox, DateRangePicker } from '@dlabsos/ui';

    let {
        productScope = $bindable(),
        allowedKinds = $bindable(),
        baseQuota = $bindable(),
        maxSubscriptionDays = $bindable(),
        resellerAgreementHash = $bindable(),
        displayNameHash = $bindable(),
        fromDate = $bindable(),
        toDate = $bindable(),
        neverExpires = $bindable(),
        kindOptions = [],
    } = $props();

    function toggleKind(kind, checked) {
        allowedKinds = checked
            ? [...new Set([...allowedKinds, kind])]
            : allowedKinds.filter((k) => k !== kind);
    }
</script>

<Field label="product_scope (pisah koma)" forId="dmo-rsl-scope" hint="kosongkan/`*` = boleh menjual semua produk">
    <Input id="dmo-rsl-scope" bind:value={productScope} placeholder="*" />
</Field>

<Field label="allowed_kinds" hint="jenis lisensi yang boleh diterbitkan reseller ini">
    <div class="dmo-kinds">
        {#each kindOptions as kind (kind)}
            <Checkbox
                checked={allowedKinds.includes(kind)}
                label={kind}
                on:change={(e) => toggleKind(kind, e.target.checked)}
            />
        {/each}
    </div>
</Field>

<div class="dmo-row">
    <div class="dmo-narrow">
        <Field label="base_quota" forId="dmo-rsl-quota" hint="jatah lisensi awal">
            <Input id="dmo-rsl-quota" type="number" bind:value={baseQuota} />
        </Field>
    </div>
    <div class="dmo-narrow">
        <Field label="max_subscription_days" forId="dmo-rsl-maxsub" hint="kosong = tanpa batas">
            <Input id="dmo-rsl-maxsub" type="number" bind:value={maxSubscriptionDays} />
        </Field>
    </div>

    <div class="dmo-validity">
        <Field label="Berlaku dari — sampai" forId="dmo-rsl-dates">
            <DateRangePicker bind:from={fromDate} bind:to={toDate} disabled={neverExpires} />
        </Field>
        <Checkbox bind:checked={neverExpires} label="Tidak pernah kedaluwarsa" />
    </div>
</div>

<Field label="reseller_agreement_hash" forId="dmo-rsl-agreement" hint="hash perjanjian reseller yang disepakati">
    <Input id="dmo-rsl-agreement" bind:value={resellerAgreementHash} placeholder="hex hash perjanjian reseller" />
</Field>

<Field label="display_name_hash (opsional)" forId="dmo-rsl-displayhash">
    <Input id="dmo-rsl-displayhash" bind:value={displayNameHash} />
</Field>

<style>
    @layer dlabsos.components {
        .dmo-row { display: flex; align-items: flex-start; gap: var(--dlabsos-space-4); flex-wrap: wrap; }
        .dmo-narrow { width: 11rem; flex-shrink: 0; }
        .dmo-validity { display: flex; flex-direction: column; gap: var(--dlabsos-space-2); }
        .dmo-kinds { display: flex; gap: var(--dlabsos-space-3); flex-wrap: wrap; }
    }
</style>
