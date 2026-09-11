<!--
  RequestResellerCertDialog — ajukan ResellerCert ke antrean DMarket Ops.

  Satu submit: server menyiapkan key milik reseller sendiri (unlock kalau sudah
  ada, generate kalau belum) lalu mengantre pengajuannya — tak ada lagi alur
  pisah "buat key di panel lain, salin pubkey, tempel di sini".

  Passphrase yang diminta di sini passphrase KEY RESELLER — bukan root. Root
  Council menandatangani terpisah di DMarket Governance > Antrean Ops.
-->
<script>
    import { Button, Input, Field, Checkbox } from '@dlabsos/ui';

    export let reseller;
    export let close;

    const NEVER_EXPIRE_EPOCH = 9999999999;
    const KINDS = ['lifetime', 'subscription'];

    let certId = reseller.signer.certId || '';
    let passphrase = '';
    let productScope = '*';
    let allowedKinds = ['lifetime'];
    let baseQuota = 10;
    let maxSubscriptionDays = '';
    let resellerAgreementHash = '';
    let holderLabel = '';
    let neverExpires = true;
    let toDate = plusYearsIso(1);
    let busy = false;
    let error = '';

    function plusYearsIso(years) {
        const d = new Date();
        d.setFullYear(d.getFullYear() + years);

        return d.toISOString().slice(0, 10);
    }

    function dateToEpoch(iso) {
        return Math.floor(new Date(`${iso}T00:00:00Z`).getTime() / 1000);
    }

    function toggleKind(kind, checked) {
        allowedKinds = checked ? [...new Set([...allowedKinds, kind])] : allowedKinds.filter((k) => k !== kind);
    }

    function validate() {
        if (!certId.trim()) return 'cert_id wajib diisi.';
        if (passphrase.length < 14) return 'Passphrase key reseller minimal 14 karakter.';
        if (allowedKinds.length === 0) return 'Pilih minimal satu allowed_kind.';
        if (baseQuota === '' || Number(baseQuota) < 0) return 'base_quota wajib diisi (0 atau lebih).';
        if (!resellerAgreementHash.trim()) return 'reseller_agreement_hash wajib diisi.';

        return '';
    }

    async function submit() {
        error = validate();
        if (error || busy) return;

        busy = true;
        const res = await reseller.requestCert({
            cert_id: certId.trim(),
            passphrase,
            product_scope: productScope.split(',').map((v) => v.trim()).filter(Boolean),
            allowed_kinds: allowedKinds,
            base_quota: Number(baseQuota),
            max_subscription_days: maxSubscriptionDays === '' ? null : Number(maxSubscriptionDays),
            reseller_agreement_hash: resellerAgreementHash.trim(),
            not_before: Math.floor(Date.now() / 1000),
            not_after: neverExpires ? NEVER_EXPIRE_EPOCH : dateToEpoch(toDate),
            holder_label: holderLabel || null,
        });
        busy = false;

        if (res) close(true);
    }
</script>

<div class="dl-reqcert">
    <p class="dl-reqcert-title">⎘ Ajukan ResellerCert</p>
    <p class="dl-reqcert-desc">
        Key reseller disiapkan di mesin ini (dibuat kalau belum ada), lalu pengajuannya masuk
        antrean DMarket Ops. Cert baru terbit setelah Root Council menandatangani.
    </p>

    {#if error}<p class="dl-reqcert-error">{error}</p>{/if}

    <div class="dl-reqcert-row">
        <Field label="Cert ID" forId="dmr-rc-certid" required>
            <Input id="dmr-rc-certid" bind:value={certId} placeholder="A19-CERT-07" />
        </Field>
        <Field label="Catatan (opsional)" forId="dmr-rc-label">
            <Input id="dmr-rc-label" bind:value={holderLabel} />
        </Field>
    </div>

    <Field label="Passphrase key reseller" hint="min. 14 karakter — bukan passphrase root" forId="dmr-rc-pass">
        <Input id="dmr-rc-pass" type="password" bind:value={passphrase} placeholder="••••••••••••••" data-autofocus />
    </Field>

    <Field label="product_scope (pisah koma)" forId="dmr-rc-scope" hint="`*` = semua produk">
        <Input id="dmr-rc-scope" bind:value={productScope} />
    </Field>

    <Field label="allowed_kinds">
        <div class="dl-reqcert-kinds">
            {#each KINDS as kind (kind)}
                <Checkbox checked={allowedKinds.includes(kind)} label={kind} on:change={(e) => toggleKind(kind, e.target.checked)} />
            {/each}
        </div>
    </Field>

    <div class="dl-reqcert-row">
        <Field label="base_quota" forId="dmr-rc-quota">
            <Input id="dmr-rc-quota" type="number" bind:value={baseQuota} />
        </Field>
        <Field label="max_subscription_days" forId="dmr-rc-maxsub" hint="kosong = tanpa batas">
            <Input id="dmr-rc-maxsub" type="number" bind:value={maxSubscriptionDays} />
        </Field>
    </div>

    <Field label="reseller_agreement_hash" forId="dmr-rc-agreement">
        <Input id="dmr-rc-agreement" bind:value={resellerAgreementHash} placeholder="hex hash perjanjian reseller" />
    </Field>

    <div class="dl-reqcert-validity">
        <Checkbox bind:checked={neverExpires} label="Tidak pernah kedaluwarsa" />
        {#if !neverExpires}
            <Field label="Berlaku sampai" forId="dmr-rc-to">
                <Input id="dmr-rc-to" type="date" bind:value={toDate} />
            </Field>
        {/if}
    </div>

    <div class="dl-reqcert-actions">
        <Button type="button" on:click={() => close(false)}>Batal</Button>
        <Button type="submit" variant="primary" loading={busy} on:click={submit}>Ajukan</Button>
    </div>
</div>

<style>
    @layer dlabsos.components {
        .dl-reqcert { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); max-width: 30rem; }
        .dl-reqcert-title { margin: 0; font-weight: 700; font-size: var(--dlabsos-fs-md); color: var(--dlabsos-text); }
        .dl-reqcert-desc { margin: 0; font-size: var(--dlabsos-fs-xs); color: var(--dlabsos-text-muted); }
        .dl-reqcert-error { margin: 0; font-size: var(--dlabsos-fs-xs); color: var(--dlabsos-danger); }
        .dl-reqcert-row { display: flex; gap: var(--dlabsos-space-3); flex-wrap: wrap; }
        .dl-reqcert-kinds { display: flex; gap: var(--dlabsos-space-3); flex-wrap: wrap; }
        .dl-reqcert-validity { display: flex; flex-direction: column; gap: var(--dlabsos-space-2); }
        .dl-reqcert-actions { display: flex; justify-content: flex-end; gap: var(--dlabsos-space-2); margin-top: var(--dlabsos-space-2); }
    }
</style>
