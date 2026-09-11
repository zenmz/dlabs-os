<!--
  UnlockReleaseSignerDialog — varian LOKAL, bukan kernel UnlockSignerDialog.
  Alasannya nyata, bukan preferensi: cert_id release signer TIDAK pernah
  prakonfigurasi di plugin ini (satu envelope key per cert_id, path vault
  `release-signer/{cert_id}`), jadi dialog harus MENANYAKAN cert_id — sementara
  komponen kernel mengasumsikan certId sudah diketahui host dan cuma meminta
  passphrase.

  Sekalian jadi tempat membuat key DAN mengajukan cert-nya. Pengajuan tak
  dipecah ke dialog sendiri karena ReleaseSignerCert tak punya field spesifik
  apa pun (capability `package.release` implisit di payloadnya) — yang
  dibutuhkan cuma cert_id + passphrase yang sudah ada di sini, plus scope.
  Pengajuan masuk antrean DMarket Ops; sebelumnya langkah ini mengharuskan
  menyalin pubkey ke panel Pendaftaran Key yang kini dihapus.
-->
<script>
    import { Button, Input, Field, Checkbox } from '@dlabsos/ui';

    export let signer;
    export let admin;
    export let close;

    const NEVER_EXPIRE_EPOCH = 9999999999;

    let certId = signer?.certId ?? '';
    let passphrase = '';
    let productScope = '*';
    let neverExpires = true;
    let toDate = plusYearsIso(1);
    let generatedPubkey = '';
    let requesting = false;

    function plusYearsIso(years) {
        const d = new Date();
        d.setFullYear(d.getFullYear() + years);

        return d.toISOString().slice(0, 10);
    }

    async function submit() {
        if (!certId.trim() || !passphrase.trim() || signer.unlocking) return;
        await admin.unlockSigner('release', passphrase, certId.trim());
        close(true);
    }

    async function generate() {
        if (!certId.trim() || passphrase.trim().length < 14) return;
        const res = await admin.generateKey(certId.trim(), passphrase);
        if (res) generatedPubkey = res.holder_pubkey;
    }

    async function requestCert() {
        if (!certId.trim() || passphrase.trim().length < 14 || requesting) return;
        requesting = true;
        const res = await admin.requestCert({
            cert_id: certId.trim(),
            passphrase,
            product_scope: productScope.split(',').map((v) => v.trim()).filter(Boolean),
            not_before: Math.floor(Date.now() / 1000),
            not_after: neverExpires ? NEVER_EXPIRE_EPOCH : Math.floor(new Date(`${toDate}T00:00:00Z`).getTime() / 1000),
        });
        requesting = false;
        if (res) close(true);
    }
</script>

<div class="dl-unlock">
    <p class="dl-unlock-title">⚿ Release Signer</p>

    <Field label="Cert ID" hint="cert_type release-signer — TERPISAH dari operational issuer" forId="dmrp-certid">
        <Input id="dmrp-certid" bind:value={certId} placeholder="RSC-02" />
    </Field>

    <Field label="Passphrase" hint="min. 14 karakter / 5 kata diceware">
        <Input type="password" bind:value={passphrase} placeholder="••••••••••••••" data-autofocus />
    </Field>

    <Field label="product_scope (pisah koma)" hint="hanya dipakai saat mengajukan cert; `*` = semua produk" forId="dmrp-scope">
        <Input id="dmrp-scope" bind:value={productScope} />
    </Field>

    <div class="dl-unlock-validity">
        <Checkbox bind:checked={neverExpires} label="Cert tidak pernah kedaluwarsa" />
        {#if !neverExpires}
            <Field label="Berlaku sampai" forId="dmrp-to">
                <Input id="dmrp-to" type="date" bind:value={toDate} />
            </Field>
        {/if}
    </div>

    {#if generatedPubkey}
        <p class="dl-unlock-desc">
            Key dibuat. holder_pubkey: <code>{generatedPubkey}</code> — lanjutkan dengan "Ajukan Cert"
            supaya pengajuannya masuk antrean DMarket Ops.
        </p>
    {:else}
        <p class="dl-unlock-desc">
            Belum punya key untuk cert ini? "Ajukan Cert" menyiapkan key sekalian (dibuat kalau belum
            ada) lalu mengantre pengajuannya — release baru lolos verifikasi setelah Root Council
            menandatangani.
        </p>
    {/if}

    <div class="dl-unlock-actions">
        <Button type="button" on:click={() => close(false)}>Batal</Button>
        <Button type="button" variant="secondary" disabled={!certId.trim() || passphrase.trim().length < 14} on:click={generate}>Buat Key</Button>
        <Button type="button" variant="secondary" loading={requesting} disabled={!certId.trim() || passphrase.trim().length < 14} on:click={requestCert}>Ajukan Cert</Button>
        <Button type="submit" variant="primary" loading={signer.unlocking} disabled={!certId.trim() || !passphrase.trim()} on:click={submit}>Unlock</Button>
    </div>
</div>

<style>
    @layer dlabsos.components {
        .dl-unlock { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); max-width: 24rem; }
        .dl-unlock-title { margin: 0; font-weight: 700; font-size: var(--dlabsos-fs-md); color: var(--dlabsos-text); }
        .dl-unlock-desc { margin: 0; font-size: var(--dlabsos-fs-xs); color: var(--dlabsos-text-muted); word-break: break-all; }
        .dl-unlock-validity { display: flex; flex-direction: column; gap: var(--dlabsos-space-2); }
        .dl-unlock-actions { display: flex; justify-content: flex-end; gap: var(--dlabsos-space-2); margin-top: var(--dlabsos-space-2); flex-wrap: wrap; }
    }
</style>
