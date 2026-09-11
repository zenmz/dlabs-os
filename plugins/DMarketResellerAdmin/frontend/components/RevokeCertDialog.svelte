<!--
  RevokeCertDialog — dialog body (ctx.ui.dialog, chrome:true) utk revoke ResellerCert
  dengan pilihan cascade. Footer button LABEL BERUBAH REAKTIF sesuai mode dipilih:
  none/from_issue_counter → "Revoke Now"; all → SELALU "Ajukan ke Root Ops" (invariant
  — cascade `all` tak pernah bisa dieksekusi admin sendiri, lihat mockup
  40-admin/30-reseller-management.md). Mode `all` di plugin ini cuma menunjukkan
  toast pengarahan ke plugin DMarket Governance (root ceremony cascade-revoke
  sungguhan ada di sana, bukan di sini).
-->
<script>
    import { Button, Input, Textarea, Field } from '@dlabsos/ui';

    export let cert;
    export let admin;
    export let close;

    let mode = 'none'; // none | from_issue_counter | all
    let fromCounter = cert.used;
    // Kosong = seluruh scope cert. Diisi = daftar product_id dipisah koma.
    let scopeNarrow = '';
    let reason = '';
    let submitting = false;
    // Satu kunci idempotensi per pembukaan dialog: retry percobaan yang sama aman,
    // dialog yang dibuka lagi menghasilkan kunci baru (lihat catatan di store).
    const requestId = crypto.randomUUID();

    $: buttonLabel = mode === 'all' ? 'Ajukan ke Root Ops' : 'Revoke Now';
    $: canSubmit = reason.trim().length > 0 && !submitting && (mode !== 'from_issue_counter' || fromCounter >= 0);

    async function submit() {
        if (!canSubmit) return;

        // mode=all TETAP dikirim ke server: server yang otoritatif menolaknya
        // (409) dan mengarahkan ke root ceremony. Menghentikannya di klien
        // berarti UI menebak aturan yang bukan miliknya.
        submitting = true;
        const done = await admin.cascadeRevoke(cert.certId, mode, {
            fromIssueCounter: mode === 'from_issue_counter' ? Number(fromCounter) : null,
            productScope: scopeNarrow.trim() ? scopeNarrow.split(',').map((s) => s.trim()).filter(Boolean) : null,
            reasonCode: reason.trim(),
            requestId,
        });
        submitting = false;
        if (done) close();
    }
</script>

<div class="dma-revoke">
    <p class="dma-revoke-title">⚠ Revoke ResellerCert {cert.certId}</p>
    <p class="dma-revoke-desc">
        Menghentikan penerbitan event BARU oleh cert ini. Dampak lisensi end-user yang
        sudah terbit tergantung mode cascade. Tindakan tercatat permanen.
    </p>

    <div class="dma-revoke-modes">
        <label class="dma-revoke-mode">
            <input type="radio" bind:group={mode} value="none" />
            <span><strong>none</strong> — hanya cert dicabut; semua lisensi descendants yang sudah valid TETAP aktif (default, aman bagi buyer).</span>
        </label>
        <label class="dma-revoke-mode">
            <input type="radio" bind:group={mode} value="from_issue_counter" />
            <span><strong>from_issue_counter</strong> — revoke issue dgn counter ≥ N (fork/compromise sejak titik tertentu).</span>
        </label>
        {#if mode === 'from_issue_counter'}
            <Input type="number" bind:value={fromCounter} />
        {/if}
        <label class="dma-revoke-mode">
            <input type="radio" bind:group={mode} value="all" />
            <span><strong>all</strong> — SEMUA descendants dicabut (fraud masal/key compromise). ⚠ butuh ROOT COUNCIL 2-of-3 — bukan operational.</span>
        </label>
    </div>

    <Field label="Persempit ke produk (opsional)" hint="daftar product_id dipisah koma; kosong = seluruh scope cert" forId="dma-revoke-scope">
        <Input id="dma-revoke-scope" bind:value={scopeNarrow} placeholder="plugin:foo, widget:bar" />
    </Field>

    <Field label="Alasan (reason_code, tercatat di event)" forId="dma-revoke-reason">
        <Textarea id="dma-revoke-reason" rows={2} bind:value={reason} placeholder="compromise / key bocor" data-autofocus />
    </Field>

    <div class="dma-form-actions">
        <Button type="button" on:click={() => close()}>Batal</Button>
        <Button type="submit" variant="danger" loading={submitting} disabled={!canSubmit} on:click={submit}>{buttonLabel}</Button>
    </div>
</div>

<style>
    @layer dlabsos.components {
        .dma-revoke { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); max-width: 28rem; }
        .dma-revoke-title { margin: 0; font-weight: 700; color: var(--dlabsos-danger); }
        .dma-revoke-desc { margin: 0; font-size: var(--dlabsos-fs-sm); color: var(--dlabsos-text-muted); }
        .dma-revoke-modes { display: flex; flex-direction: column; gap: var(--dlabsos-space-2); }
        .dma-revoke-mode { display: flex; gap: var(--dlabsos-space-2); font-size: var(--dlabsos-fs-sm); cursor: pointer; }
        .dma-revoke-mode input { margin-top: 0.2rem; flex-shrink: 0; }
        .dma-form-actions { display: flex; justify-content: flex-end; gap: var(--dlabsos-space-2); margin-top: var(--dlabsos-space-1); }
    }
</style>
