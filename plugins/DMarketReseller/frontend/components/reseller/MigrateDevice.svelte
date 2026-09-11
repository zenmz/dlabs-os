<!--
  MigrateDevice — bantu buyer pindah device (re-issue binding node baru); TIDAK
  mengonsumsi kuota.

  Perbedaan penting dari prototipe lama: node pubkey baru DIISI operator (dulu
  diacak sendiri oleh UI — nilai yang tak pernah ada di dunia nyata), dan
  guardrail cooldown 24 jam / batas 3× per 90 hari TIDAK lagi dihitung di sini.
  Keduanya ditegakkan `MigrationGuard` di server dari rantai event sungguhan;
  UI menampilkan penolakannya apa adanya. Menghitungnya dua kali cuma
  menciptakan versi kedua yang bisa berbeda.
-->
<script>
    import { createEventDispatcher } from 'svelte';
    import { Button, Checkbox, Breadcrumb, Input, Field, Select } from '@dlabsos/ui';

    export let license;
    export let ctx;
    export let reseller;

    const dispatch = createEventDispatcher();

    let newPubkey = '';
    let reasonCode = 'device_lost';
    let identityConfirmed = false;
    let submitting = false;

    $: canSubmit = identityConfirmed && newPubkey.trim().length > 0 && !submitting;

    async function approve() {
        if (!canSubmit) return;

        const ok = await ctx.ui.confirm({
            message: `Pindahkan lisensi ${license.id} dari ${license.buyerNode} ke ${newPubkey.trim()}? Binding lama berhenti berlaku.`,
            confirmLabel: 'Setujui Migrasi',
        });
        if (!ok) return;

        submitting = true;
        const done = await reseller.migrateLicense(license.id, newPubkey.trim(), reasonCode);
        submitting = false;
        if (done) dispatch('done');
    }
</script>

<div class="dmr-page">
    <Breadcrumb items={[{ label: 'Lisensi', id: 'back' }, { label: `Migrasi — ${license.id}` }]} on:navigate={() => dispatch('back')} />

    <h2 class="dmr-page-title">⇄ Migrasi Device — Lisensi {license.id}</h2>

    <div class="dmr-approve-section">
        <h3>Binding saat ini</h3>
        <dl class="dmr-order-meta">
            <div><dt>license_id</dt><dd>{license.id} ({license.productId})</dd></div>
            <div><dt>node lama</dt><dd><code class="dmr-mono">{license.buyerNode}</code></dd></div>
        </dl>
    </div>

    <form class="dmr-migrate-form" on:submit|preventDefault={approve}>
        <div class="dmr-approve-section">
            <h3>Device baru</h3>
            <Field label="node_pubkey baru" hint="salin dari buyer — bukan nilai yang bisa ditebak aplikasi" forId="dmr-migrate-key">
                <Input id="dmr-migrate-key" bind:value={newPubkey} placeholder="endpoint/node pubkey device baru" />
            </Field>
            <Field label="Alasan" forId="dmr-migrate-reason">
                <Select id="dmr-migrate-reason" bind:value={reasonCode} options={['device_lost', 'device_replaced', 'hardware_failure']} />
            </Field>
            <Checkbox bind:checked={identityConfirmed} label="Identitas & riwayat transaksi buyer sudah kucocokkan" />
            <p class="dmr-order-hint">
                Cooldown 24 jam dan batas 3 migrasi per 90 hari ditegakkan server; kalau tertahan, pesannya
                muncul apa adanya di sini.
            </p>
        </div>

        <div class="dmr-form-actions">
            <Button type="button" on:click={() => dispatch('back')}>Batal</Button>
            <Button
                type="submit"
                variant="primary"
                loading={submitting}
                disabled={!canSubmit}
                title={canSubmit ? '' : 'isi node pubkey baru & centang verifikasi dulu'}
            >
                Setujui Migrasi
            </Button>
        </div>
    </form>
</div>

<style>
    @layer dlabsos.components {
        .dmr-page { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); }
        .dmr-page-title { margin: 0; font-size: var(--dlabsos-fs-lg); }
        /* <form> pembungkus — gap sama dgn .dmr-page & margin:0 (UA stylesheet kadang beri form
           margin bawaan) supaya bungkus form tak mengubah tampilan. */
        .dmr-migrate-form { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); margin: 0; }
        .dmr-approve-section { display: flex; flex-direction: column; gap: var(--dlabsos-space-2); padding: var(--dlabsos-space-3); border: 1px solid var(--dlabsos-divider); border-radius: var(--dlabsos-radius-md); }
        .dmr-approve-section h3 { margin: 0; font-size: var(--dlabsos-fs-sm); color: var(--dlabsos-text-muted); text-transform: uppercase; letter-spacing: 0.03em; }
        .dmr-order-meta { display: flex; flex-direction: column; gap: var(--dlabsos-space-1); margin: 0; }
        .dmr-order-meta div { display: flex; gap: var(--dlabsos-space-2); font-size: var(--dlabsos-fs-sm); }
        .dmr-order-meta dt { flex: 0 0 7rem; color: var(--dlabsos-text-muted); margin: 0; }
        .dmr-order-meta dd { margin: 0; color: var(--dlabsos-text); word-break: break-all; }
        .dmr-mono { font-size: var(--dlabsos-fs-xs); }
        .dmr-order-hint { margin: 0; color: var(--dlabsos-text-muted); font-size: var(--dlabsos-fs-sm); }
        .dmr-form-actions { display: flex; justify-content: flex-end; gap: var(--dlabsos-space-2); }
    }
</style>
