<!--
  ReleaseForm — dialog body (ctx.ui.dialog, chrome:true) untuk release baru.
  Artifact = FILE SUNGGUHAN (zip hasil plugin:pack/widget:pack); hash/size/
  manifest_hash TIDAK dihitung di browser — server yang menghitungnya dari bytes
  yang diterima, supaya angka yang ditandatangani selalu berasal dari bytes yang
  benar-benar disimpan (bukan klaim client).

  Tanda Tangani Release memakai RELEASE SIGNER — terpisah dari operational
  issuer (40-package-delivery.md "key separation").
-->
<script>
    import { Button, Input, Select, Field } from '@dlabsos/ui';
    import UnlockReleaseSignerDialog from './UnlockReleaseSignerDialog.svelte';

    export let admin;
    export let ctx;
    export let close;

    let file = null;
    let productId = '';
    let version = '';
    let platform = 'any';
    let artifactFormat = 'dlabsos-plugin-zip';
    let minKernel = '0.0.0';
    let maxKernel = '';
    let sourceProtection = 'none';
    let submitting = false;

    function pickFile(event) {
        file = event.currentTarget.files?.[0] ?? null;
        if (productId.startsWith('widget:')) artifactFormat = 'dlabsos-widget-zip';
    }

    async function doPublish() {
        if (!file || !productId.trim() || !version.trim() || submitting) return;

        if (!admin.signer.release.unlocked) {
            const unlocked = await ctx.ui.dialog({
                component: UnlockReleaseSignerDialog,
                props: { signer: admin.signer.release, admin },
            });
            if (!unlocked) return;
        }

        const ok = await ctx.ui.confirm({
            message: `Tanda tangani & publikasikan ${productId} v${version} dari file "${file.name}"? Metadata content-addressed dan append-only — perbaikan = release_id baru, penarikan = Withdrawal. Ditandatangani RELEASE SIGNER ${admin.signer.release.certId}.`,
            confirmLabel: 'Tanda Tangani',
        });
        if (!ok) return;

        submitting = true;
        const done = await admin.publishRelease({
            file,
            productId: productId.trim(),
            version: version.trim(),
            platform,
            artifactFormat,
            minKernel,
            maxKernel,
            sourceProtection,
        });
        submitting = false;
        if (done) close();
    }
</script>

<div class="dma-releaseform">
    <Field
        label="Artifact (zip hasil plugin:pack / widget:pack)"
        hint={file ? `${file.name} · ${(file.size / 1024 / 1024).toFixed(2)} MB` : 'sha256, ukuran, dan manifest_hash dihitung server dari bytes ini'}
    >
        <input type="file" accept=".zip,application/zip" on:change={pickFile} />
    </Field>

    <Field label="Product ID" hint="wajib sama dengan manifest & entitlement; produknya harus sudah ada di katalog" forId="dma-relf-pid">
        <Input id="dma-relf-pid" bind:value={productId} placeholder="plugin:dcode" />
    </Field>

    <div class="dma-form-row">
        <Field label="Package version" forId="dma-relf-ver">
            <Input id="dma-relf-ver" bind:value={version} placeholder="0.8.0" />
        </Field>
        <Field label="Platform" forId="dma-relf-plat">
            <Select id="dma-relf-plat" bind:value={platform} options={['any', 'darwin-arm64', 'linux-x64', 'windows-x64']} />
        </Field>
    </div>

    <div class="dma-form-row">
        <Field label="Format artifact" forId="dma-relf-fmt">
            <Select id="dma-relf-fmt" bind:value={artifactFormat} options={['dlabsos-plugin-zip', 'dlabsos-widget-zip']} />
        </Field>
        <Field label="Source protect" forId="dma-relf-sp">
            <Select id="dma-relf-sp" bind:value={sourceProtection} options={['none', 'dlabs-php-loader-v1']} />
        </Field>
    </div>

    <div class="dma-form-row">
        <Field label="Kompat kernel min" forId="dma-relf-kmin">
            <Input id="dma-relf-kmin" bind:value={minKernel} />
        </Field>
        <Field label="Kompat kernel max" hint="kosong = null" forId="dma-relf-kmax">
            <Input id="dma-relf-kmax" bind:value={maxKernel} />
        </Field>
    </div>

    <p class="dma-form-hint">
        Signer: RELEASE SIGNER {admin.signer.release.certId || '(belum di-unlock)'} — capability
        <code>package.release</code>. ⚠ BUKAN operational license issuer: key &amp; cert sengaja terpisah.
    </p>

    <div class="dma-form-actions">
        <Button type="button" on:click={() => close()}>Batal</Button>
        <Button type="submit" variant="primary" loading={submitting} disabled={!file || !productId.trim() || !version.trim()} on:click={doPublish}>
            Tanda Tangani Release
        </Button>
    </div>
</div>

<style>
    @layer dlabsos.components {
        .dma-releaseform { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); max-width: 30rem; }
        .dma-form-row { display: grid; grid-template-columns: 1fr 1fr; gap: var(--dlabsos-space-3); }
        .dma-form-hint { margin: 0; font-size: var(--dlabsos-fs-xs); color: var(--dlabsos-text-muted); }
        .dma-form-actions { display: flex; justify-content: flex-end; gap: var(--dlabsos-space-2); margin-top: var(--dlabsos-space-1); }
    }
</style>
