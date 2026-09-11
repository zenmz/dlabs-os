<!--
  RevokeLicenseDialog — dialog body (ctx.ui.dialog, chrome:true). Revoke lisensi
  INDIVIDUAL satu buyer — BUKAN cascade (lihat mockup 30-reseller/50-revoke.md,
  reseller tak punya UI cascade sama sekali).
-->
<script>
    import { Button } from '@dlabsos/ui';

    export let license;
    export let reseller;
    export let close;

    let reason = 'refund';
    let submitting = false;

    async function submit() {
        if (submitting) return;
        submitting = true;
        const done = await reseller.revokeLicense(license.id, reason);
        submitting = false;
        if (done) close();
    }
</script>

<div class="dmr-revoke">
    <p class="dmr-revoke-title">⚠ Konfirmasi Revoke Lisensi</p>
    <p class="dmr-revoke-desc">
        Lisensi #{license.id} ({license.productId}) akan dicabut. Device buyer kehilangan akses
        saat ledger ini tersebar. Tindakan ini tercatat permanen & tak bisa di-undo. Kuota TIDAK kembali.
    </p>

    <div class="dmr-revoke-modes">
        <label class="dmr-radio-inline"><input type="radio" bind:group={reason} value="refund" /> refund</label>
        <label class="dmr-radio-inline"><input type="radio" bind:group={reason} value="fraud" /> fraud</label>
        <label class="dmr-radio-inline"><input type="radio" bind:group={reason} value="duplicate" /> duplicate</label>
        <label class="dmr-radio-inline"><input type="radio" bind:group={reason} value="buyer-request" /> buyer-request</label>
    </div>

    <p class="dmr-revoke-desc">
        Hanya `reason_code` di atas yang ikut ditandatangani ke event — catatan bebas tidak
        disediakan supaya tak ada ilusi bahwa ia tersimpan di ledger.
    </p>

    <div class="dmr-form-actions">
        <Button type="button" on:click={() => close()}>Batal</Button>
        <Button type="submit" variant="danger" loading={submitting} on:click={submit}>Revoke Now</Button>
    </div>
</div>

<style>
    @layer dlabsos.components {
        .dmr-revoke { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); max-width: 24rem; }
        .dmr-revoke-title { margin: 0; font-weight: 700; color: var(--dlabsos-danger); }
        .dmr-revoke-desc { margin: 0; font-size: var(--dlabsos-fs-sm); color: var(--dlabsos-text-muted); }
        .dmr-revoke-modes { display: flex; flex-wrap: wrap; gap: var(--dlabsos-space-2); }
        .dmr-radio-inline { display: inline-flex; align-items: center; gap: var(--dlabsos-space-1); font-size: var(--dlabsos-fs-sm); }
        .dmr-form-actions { display: flex; justify-content: flex-end; gap: var(--dlabsos-space-2); margin-top: var(--dlabsos-space-1); }
    }
</style>
