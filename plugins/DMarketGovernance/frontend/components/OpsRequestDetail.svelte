<!--
  OpsRequestDetail — Root Council menandatangani signing-request DMarketOps.
  Form root_signers ini PINDAHAN dari dmarket-ops/components/RequestDetail.svelte
  (ops tak pernah pegang root passphrase) — panggil endpoint DMarketOps
  cross-plugin (lib/opsApi.js), TIDAK ada logic ceremony baru di sini — server
  yang menjalankan CertIssuanceCeremony. pubkey sudah ada SEBELUM tanda tangan
  (dibuat+dienkripsi saat ajukan) — jadi TIDAK ADA secret seed yang perlu
  ditampilkan di sini. Berlaku untuk ketiga cert type di antrean.
-->
<script>
    import { createEventDispatcher, onMount } from 'svelte';
    import { Button, Alert } from '@dlabsos/ui';
    import { useDmarketGovernance } from '../context.js';
    import { issueOpsRequest } from '../lib/opsApi.js';
    import RootSignerList from '@dlabsos/kernel/components/dmarket/RootSignerList.svelte';
    import OpsRequestSummary from './OpsRequestSummary.svelte';

    let { request } = $props();

    const { admin } = useDmarketGovernance();
    const dispatch = createEventDispatcher();

    let rootSigners = $state([
        { holder: '', passphrase: '' },
        { holder: '', passphrase: '' },
    ]);
    let submitting = $state(false);
    let formError = $state('');

    // RUNES: `bootstrapStatus` mulai `null` dan baru terisi oleh loadBootstrapStatus() di
    // onMount. Dgn `$:`, nilai ini dihitung SEBELUM fetch selesai dan tak pernah menyusul —
    // mode insecure praktis terkunci `false` walau server bilang sebaliknya.
    const enabled = $derived(!!admin.bootstrapStatus?.insecure_mode_enabled);

    onMount(() => {
        if (!admin.bootstrapStatus) admin.loadBootstrapStatus();
    });

    async function submitIssue() {
        formError = '';
        if (rootSigners.some((s) => !s.holder.trim() || !s.passphrase)) {
            formError = 'Semua root signer wajib punya holder + passphrase.';
            return;
        }

        submitting = true;
        try {
            const updated = await issueOpsRequest(
                request.request_id,
                rootSigners.map((s) => ({ holder: s.holder, passphrase: s.passphrase })),
            );
            dispatch('updated', updated);
        } catch (e) {
            formError = e.message;
            dispatch('updated'); // request-nya sudah ditandai failed di server, refresh list
        } finally {
            submitting = false;
        }
    }
</script>

<div class="dmg-detail">
    <button type="button" class="dmg-back" on:click={() => dispatch('back')}>← Kembali ke Antrean Ops</button>

    <h2 class="dmg-page-title">{request.cert_id}</h2>

    <OpsRequestSummary {request} />

    {#if request.status === 'issued'}
        <Alert variant="success" title="Cert diterbitkan">
            event {request.result.event_hash.slice(0, 10)}… — pubkey di atas sudah dienkripsi
            passphrase Ops sendiri sejak diajukan, tak ada secret yang perlu ditangani di sini.
        </Alert>
    {:else if request.status === 'failed'}
        <Alert variant="danger" title="Gagal diterbitkan">{request.error_message}</Alert>
    {:else}
        {#if admin.bootstrapStatus && !enabled}
            <Alert variant="info" title="Penerbitan cert tidak tersedia">
                Penerbitan cert tidak tersedia di lingkungan ini.
            </Alert>
        {/if}

        {#if formError}<p class="dmg-form-error">{formError}</p>{/if}

        <form class="dmg-form" on:submit|preventDefault={submitIssue}>
            <h3 class="dmg-section-title">Root signer (min. threshold)</h3>
            <RootSignerList bind:signers={rootSigners} minRows={1} idPrefix="dmg-ops" />

            <div class="dmg-form-actions">
                <Button type="submit" variant="primary" disabled={submitting || !enabled}>
                    {submitting ? 'Menerbitkan cert…' : 'Setujui & Terbitkan'}
                </Button>
            </div>
        </form>
    {/if}
</div>

<style>
    @layer dlabsos.components {
        .dmg-detail { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); height: 100%; overflow: auto; }
        /* <form> pembungkus — gap sama dgn .dmg-detail & margin:0 (UA stylesheet kadang beri form
           margin bawaan) supaya bungkus form tak mengubah tampilan. */
        .dmg-form { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); margin: 0; }
        .dmg-back { align-self: flex-start; border: none; background: transparent; color: var(--dlabsos-blue); cursor: pointer; padding: 0; font-size: var(--dlabsos-fs-sm); }
        .dmg-back:hover { text-decoration: underline; }
        .dmg-page-title { margin: 0; font-size: var(--dlabsos-fs-lg); }
        .dmg-section-title { margin: var(--dlabsos-space-2) 0 0; font-size: var(--dlabsos-fs-sm); color: var(--dlabsos-text-muted); text-transform: uppercase; letter-spacing: 0.03em; }
        .dmg-form-error { margin: 0; font-size: var(--dlabsos-fs-xs); color: var(--dlabsos-danger); }
        .dmg-form-actions { display: flex; justify-content: flex-end; gap: var(--dlabsos-space-2); margin-top: var(--dlabsos-space-1); }
    }
</style>
