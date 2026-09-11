<!--
  UnlockAdminSignerDialog — varian LOKAL, bukan kernel UnlockSignerDialog.
  Alasannya sama seperti di DMarketReleasePublishing: cert_id admin TIDAK
  prakonfigurasi (satu envelope per cert_id di `operational-signer/{cert_id}`),
  jadi dialog harus MENANYAKANNYA — komponen kernel mengasumsikan certId sudah
  diketahui host dan hanya meminta passphrase.
-->
<script>
    import { Button, Input, Field } from '@dlabsos/ui';

    export let signer;
    export let admin;
    export let close;

    let certId = signer?.certId ?? '';
    let passphrase = '';

    async function submit() {
        if (!certId.trim() || !passphrase.trim() || signer.unlocking) return;
        await admin.unlockSigner('operational', passphrase, certId.trim());
        close(true);
    }
</script>

<div class="dl-unlock">
    <p class="dl-unlock-title">⚿ Unlock Operational Signer</p>

    <Field label="Cert ID admin" hint="cert operational signer yang menandatangani top-up/revoke" forId="dmra-certid">
        <Input id="dmra-certid" bind:value={certId} placeholder="OSC-07" />
    </Field>

    <Field label="Passphrase" hint="min. 14 karakter / 5 kata diceware">
        <Input type="password" bind:value={passphrase} placeholder="••••••••••••••" data-autofocus />
    </Field>

    <div class="dl-unlock-actions">
        <Button type="button" on:click={() => close(false)}>Batal</Button>
        <Button type="submit" variant="primary" loading={signer.unlocking} disabled={!certId.trim() || !passphrase.trim()} on:click={submit}>Unlock</Button>
    </div>
</div>

<style>
    @layer dlabsos.components {
        .dl-unlock { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); max-width: 24rem; }
        .dl-unlock-title { margin: 0; font-weight: 700; font-size: var(--dlabsos-fs-md); color: var(--dlabsos-text); }
        .dl-unlock-actions { display: flex; justify-content: flex-end; gap: var(--dlabsos-space-2); margin-top: var(--dlabsos-space-2); }
    }
</style>
