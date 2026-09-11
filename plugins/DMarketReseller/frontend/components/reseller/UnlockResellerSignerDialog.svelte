<!--
  UnlockResellerSignerDialog — varian LOKAL (bukan kernel UnlockSignerDialog).
  Alasannya nyata: cert_id reseller TIDAK prakonfigurasi — satu envelope key
  per cert_id di vault `reseller/{cert_id}`, dan satu mesin bisa saja memegang
  lebih dari satu. Komponen kernel mengasumsikan certId sudah diketahui host.

  Sekaligus tempat MEMBUAT key reseller pertama kali. Untuk MENGAJUKAN
  cert-nya, pakai "Ajukan Cert" (RequestResellerCertDialog) — satu langkah,
  tanpa menyalin pubkey ke panel lain.
-->
<script>
    import { Button, Input, Field, Select } from '@dlabsos/ui';

    export let reseller;
    export let close;

    const signer = reseller.signer;
    const known = reseller.availableCerts.map((c) => c.cert_id);

    let certId = signer.certId || known[0] || '';
    let passphrase = '';
    let generatedPubkey = '';
    let busy = false;

    async function submit() {
        if (!certId.trim() || !passphrase.trim() || busy) return;
        busy = true;
        await reseller.unlockSigner(passphrase, certId.trim());
        busy = false;
        close(true);
    }

    async function generate() {
        if (!certId.trim() || passphrase.trim().length < 14 || busy) return;
        busy = true;
        const res = await reseller.generateKey(certId.trim(), passphrase);
        busy = false;
        if (res) generatedPubkey = res.holder_pubkey;
    }
</script>

<div class="dl-unlock">
    <p class="dl-unlock-title">⚿ Unlock Signer Reseller</p>

    {#if known.length > 0}
        <Field label="Cert yang key-nya ada di mesin ini" forId="dmr-certpick">
            <Select id="dmr-certpick" bind:value={certId} options={known} />
        </Field>
    {/if}

    <Field label="Cert ID" hint="cert_type reseller; isi manual kalau key-nya belum dibuat di sini" forId="dmr-certid">
        <Input id="dmr-certid" bind:value={certId} placeholder="A19-CERT-07" />
    </Field>

    <Field label="Passphrase" hint="min. 14 karakter / 5 kata diceware">
        <Input type="password" bind:value={passphrase} placeholder="••••••••••••••" data-autofocus />
    </Field>

    {#if generatedPubkey}
        <p class="dl-unlock-desc">
            Key dibuat. <code>{generatedPubkey}</code> — lanjutkan dengan "Ajukan Cert" supaya
            pengajuannya masuk antrean DMarket Ops. Sebelum cert-nya tiba di forest, offer &amp; lisensi
            belum akan lolos verifikasi.
        </p>
    {:else}
        <p class="dl-unlock-desc">
            Belum punya key untuk cert ini? "Buat Key" membuat envelope ber-passphrase di mesin ini.
            Atau langsung pakai "Ajukan Cert" — key disiapkan sekalian di sana.
        </p>
    {/if}

    <div class="dl-unlock-actions">
        <Button type="button" on:click={() => close(false)}>Batal</Button>
        <Button type="button" variant="secondary" disabled={!certId.trim() || passphrase.trim().length < 14 || busy} on:click={generate}>Buat Key</Button>
        <Button type="submit" variant="primary" loading={busy} disabled={!certId.trim() || !passphrase.trim()} on:click={submit}>Unlock</Button>
    </div>
</div>

<style>
    @layer dlabsos.components {
        .dl-unlock { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); max-width: 24rem; }
        .dl-unlock-title { margin: 0; font-weight: 700; font-size: var(--dlabsos-fs-md); color: var(--dlabsos-text); }
        .dl-unlock-desc { margin: 0; font-size: var(--dlabsos-fs-xs); color: var(--dlabsos-text-muted); word-break: break-all; }
        .dl-unlock-actions { display: flex; justify-content: flex-end; gap: var(--dlabsos-space-2); margin-top: var(--dlabsos-space-2); }
    }
</style>
