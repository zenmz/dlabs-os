<!--
  ProductForm — dialog body (ctx.ui.dialog, chrome:true) utk tambah/edit ProductDefinition.
  product=null → mode tambah. Publish & Retire lewat ctx.ui.confirm (confirmWord=product_id)
  sesuai kontrak dialog kernel — TIDAK bikin modal sendiri. Harga TIDAK di sini —
  harga hidup di VendorOffer (App\Licensing\Catalog\VendorOffer), bukan ProductDefinition.
-->
<script>
    import { Button, Input, Textarea, Select, Checkbox, Field } from '@dlabsos/ui';

    export let product = null;
    export let admin;
    export let ctx;
    export let close;

    const isEdit = !!product;
    const isImmutableId = isEdit && product.status !== 'draft';

    let name = product?.name ?? '';
    let id = product?.id ?? '';
    let description = product?.description ?? '';
    let lifetime = product?.availableKinds?.includes('lifetime') ?? true;
    let subscription = product?.availableKinds?.includes('subscription') ?? false;
    let allowedTermsDays = (product?.allowedTermsDays ?? []).join(', ');
    let minKernel = product?.minKernel ?? '0.0.0';
    let maxKernel = product?.maxKernel ?? '';
    let termsVersion = product?.termsVersion ?? 'v1';
    let termsHash = product?.termsHash ?? '';

    $: canSign = admin.signer.operational.unlocked;

    function collect() {
        const availableKinds = [...(lifetime ? ['lifetime'] : []), ...(subscription ? ['subscription'] : [])];

        return {
            id, name, description,
            availableKinds: availableKinds.length ? availableKinds : ['lifetime'],
            allowedTermsDays: allowedTermsDays.trim()
                ? allowedTermsDays.split(',').map((s) => parseInt(s.trim(), 10)).filter((n) => !Number.isNaN(n))
                : null,
            minKernel, maxKernel, termsVersion, termsHash,
        };
    }

    function saveDraft() {
        if (!id.trim() || !name.trim()) return;
        admin.saveProductDraft(collect());
        close();
    }

    async function doPublish() {
        if (!id.trim() || !name.trim() || !termsHash.trim()) return;
        admin.saveProductDraft(collect());
        const ok = await ctx.ui.confirm({
            message: `Publish "${name}" (${id}) ke katalog? Setelah publish, object content-addressed tak bisa dihapus — perbaikan = versi baru signed, product_id terkunci permanen.`,
            confirmWord: id,
            confirmLabel: 'Tanda Tangani',
        });
        if (!ok) return;
        const published = await admin.publishProduct(collect());
        if (published) close();
    }
</script>

<div class="dma-productform">
    <p class="dma-form-status">{isEdit ? (product.status === 'draft' ? '◇ Draft' : product.status === 'retired' ? '○ Retired' : '✓ Verified') : '◇ Draft (baru)'}</p>

    <Field label="Nama tampilan" forId="dma-pf-name">
        <Input id="dma-pf-name" bind:value={name} placeholder="DCode Studio" />
    </Field>

    <Field label="Product ID" hint="pola: dlabsos-core | plugin:{'{'}slug{'}'} | widget:{'{'}slug{'}'} — immutable setelah publish" forId="dma-pf-id">
        <Input id="dma-pf-id" bind:value={id} placeholder="plugin:dcode" disabled={isImmutableId} />
    </Field>

    <Field label="Kind lisensi yang dijual">
        <Checkbox bind:checked={lifetime} label="Lifetime" />
        <Checkbox bind:checked={subscription} label="Subscription" />
    </Field>

    {#if subscription}
        <Field label="Term hari yang diizinkan" hint="pisah koma, mis. 30, 180, 365" forId="dma-pf-terms-days">
            <Input id="dma-pf-terms-days" bind:value={allowedTermsDays} placeholder="30, 180, 365" />
        </Field>
    {/if}

    <Field label="Deskripsi" forId="dma-pf-desc">
        <Textarea id="dma-pf-desc" rows={3} bind:value={description} />
    </Field>

    <div class="dma-form-row">
        <Field label="Kompat kernel min" forId="dma-pf-kmin">
            <Input id="dma-pf-kmin" bind:value={minKernel} />
        </Field>
        <Field label="Kompat kernel max" hint="kosong = null" forId="dma-pf-kmax">
            <Input id="dma-pf-kmax" bind:value={maxKernel} />
        </Field>
    </div>

    <div class="dma-form-row">
        <Field label="Terms version" forId="dma-pf-terms-version">
            <Select id="dma-pf-terms-version" bind:value={termsVersion} options={['v1']} />
        </Field>
        <Field label="Terms hash" hint="sha256 hex dokumen terms" forId="dma-pf-terms-hash">
            <Input id="dma-pf-terms-hash" bind:value={termsHash} placeholder="64 karakter hex" />
        </Field>
    </div>

    <!-- Enter di form ini menyimpan DRAFT, bukan Publish — walau Publish yang
         `variant="primary"`. Publish menandatangani & menyiarkan produk ke katalog
         (butuh signer ter-unlock, dan tak bisa ditarik semudah menyimpan draft),
         jadi ia tetap butuh klik sadar. `type="submit"` di sini juga yang pertama
         di urutan DOM, sesuai aturan tombol default HTML. -->
    <div class="dma-form-actions">
        <Button on:click={() => close()}>Batal</Button>
        <Button variant="secondary" type="submit" on:click={saveDraft}>Simpan Draft</Button>
        <Button variant="primary" disabled={!canSign} title={canSign ? '' : 'unlock signer dulu'} on:click={doPublish}>Publish</Button>
    </div>
</div>

<style>
    @layer dlabsos.components {
        .dma-productform { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); max-width: 26rem; }
        .dma-form-status { margin: 0; font-size: var(--dlabsos-fs-sm); color: var(--dlabsos-text-muted); }
        .dma-form-row { display: grid; grid-template-columns: 1fr 1fr; gap: var(--dlabsos-space-3); }
        .dma-form-actions { display: flex; justify-content: flex-end; gap: var(--dlabsos-space-2); margin-top: var(--dlabsos-space-1); }
    }
</style>
