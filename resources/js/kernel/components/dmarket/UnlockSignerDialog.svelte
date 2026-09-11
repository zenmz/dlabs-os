<!--
  UnlockSignerDialog — dialog body shared kernel (ctx.ui.dialog, chrome:true),
  superset dari 5 salinan identik/mirip di plugin dmarket-* (catalog,
  order-approval, release-publishing, reseller-admin = 4 salinan persis dgn
  props admin+kind; dmarket-reseller = varian 1-signer tanpa kind/certId).

  Props-only (bukan store+kind mentah) karena bentuk store TAK seragam lintas
  plugin:
  - varian admin (catalog/order-approval/release-publishing/reseller-admin):
    store.signer[kind] = { unlocked, unlocking, certId }, unlock lewat
    store.unlockSigner(kind, passphrase).
  - varian dmarket-reseller: store.signer = { unlocked, unlocking } (flat,
    tanpa kind/certId), unlock lewat store.unlockSigner(passphrase) — tak ada
    parameter kind sama sekali.
  Dua bentuk itu tak bisa didamaikan tanpa introspeksi store scara implisit,
  jadi komponen ini terima `signer` (state ternormalisasi) + `onUnlock`
  (callback passphrase-only) dari host — host yg resolve store.signer[kind]
  vs store.signer & bungkus unlockSigner-nya. Ini juga cocok dgn constraint
  dialog di-mount di portal ctx.ui.dialog DI LUAR context tree (getContext tak
  menjangkaunya di sana).
-->
<script>
    import { Button, Input, Checkbox, Field } from '@dlabsos/ui';

    export let signer; // { unlocked, unlocking, certId? } — certId opsional (varian reseller tak punya)
    export let kind = 'operational'; // 'operational' | 'release' — cuma dipakai saat signer.certId ada
    export let title = ''; // override label; kosong = derive dari certId/kind
    export let description = ''; // teks pengganti meta cert (dipakai varian reseller)
    export let checkboxLabel = 'Ingat sampai idle 15 menit';
    export let onUnlock; // async (passphrase) => void
    export let close;

    let passphrase = '';
    let remember = true;

    $: resolvedTitle = title || (signer?.certId ? (kind === 'release' ? 'Release Signer' : 'Operational Signer') : 'Signer');

    async function submit() {
        if (!passphrase.trim() || signer.unlocking) return;
        await onUnlock(passphrase);
        close(true);
    }
</script>

<div class="dl-unlock">
    <p class="dl-unlock-title">⚿ Unlock {resolvedTitle}</p>

    {#if signer?.certId}
        <dl class="dl-unlock-meta">
            <div><dt>Cert</dt><dd>{signer.certId} ({kind})</dd></div>
            <div><dt>Mesin</dt><dd>machine-id terikat (✓ cocok)</dd></div>
        </dl>
    {:else if description}
        <p class="dl-unlock-desc">{description}</p>
    {/if}

    <Field label="Passphrase" hint="min. 14 karakter / 5 kata diceware">
        <Input type="password" bind:value={passphrase} placeholder="••••••••••••••" data-autofocus />
    </Field>

    <Checkbox bind:checked={remember} label={checkboxLabel} />

    <div class="dl-unlock-actions">
        <Button type="button" on:click={() => close(false)}>Batal</Button>
        <Button type="submit" variant="primary" loading={signer.unlocking} disabled={!passphrase.trim()} on:click={submit}>Unlock</Button>
    </div>
</div>

<style>
    @layer dlabsos.components {
        .dl-unlock { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); max-width: 22rem; }
        .dl-unlock-title { margin: 0; font-weight: 700; font-size: var(--dlabsos-fs-md); color: var(--dlabsos-text); }
        .dl-unlock-meta { display: flex; flex-direction: column; gap: var(--dlabsos-space-1); margin: 0; font-size: var(--dlabsos-fs-sm); }
        .dl-unlock-meta div { display: flex; justify-content: space-between; gap: var(--dlabsos-space-3); }
        .dl-unlock-meta dt { color: var(--dlabsos-text-muted); margin: 0; }
        .dl-unlock-meta dd { margin: 0; color: var(--dlabsos-text); }
        .dl-unlock-desc { margin: 0; font-size: var(--dlabsos-fs-sm); color: var(--dlabsos-text-muted); }
        .dl-unlock-actions { display: flex; justify-content: flex-end; gap: var(--dlabsos-space-2); margin-top: var(--dlabsos-space-2); }
    }
</style>
