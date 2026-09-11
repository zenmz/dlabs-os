<!--
  CeremonyDetail — langkah 2-3 ceremony multisig: kumpulkan signature council lalu
  Apply. Admin (aggregator) TIDAK pernah memegang root private key — hanya
  menggabungkan signature independen (RootCeremonyAggregator::aggregate() di
  backend). Signature didapat offline via CLI
  `governance:root:sign-share {request_id} {holder}`, hasilnya
  ({key_id,signature}) diimpor lewat dialog di sini.
-->
<script>
    import { createEventDispatcher } from 'svelte';
    import { Button, Breadcrumb, StatusText } from '@dlabsos/ui';
    import { statusState, statusLabel } from '../lib/status.js';
    import ImportSignatureDialog from './ImportSignatureDialog.svelte';

    export let proposal;
    export let ctx;
    export let admin;

    const dispatch = createEventDispatcher();

    $: ready = admin.thresholdReached(proposal);

    async function importSig() {
        const entry = await ctx.ui.dialog({ title: 'Impor Signature', component: ImportSignatureDialog });
        if (entry) await admin.importSignature(proposal.id, entry);
    }

    function reverify() {
        ctx?.ui?.toast?.({ message: 'Signature diverifikasi ulang saat impor & apply — dicek server (RootCeremonyAggregator/RootPolicy).', variant: 'info' });
    }

    async function apply() {
        const ok = await ctx.ui.confirm({
            message: `${proposal.id.slice(0, 8)}… · ${proposal.title} — menulis cert/event bertthreshold-sign root ke ledger governance well-known. PERMANEN & disebar ke semua build/mesh. Admin TIDAK menandatangani ini — hanya menyebarkan hasil council.`,
            confirmLabel: 'Apply Now',
        });
        if (!ok) return;
        await admin.applyProposal(proposal.id);
        dispatch('back');
    }
</script>

<div class="dma-page">
    <Breadcrumb items={[{ label: 'Root Operations', id: 'back' }, { label: proposal.id.slice(0, 8) + '…' }]} on:navigate={() => dispatch('back')} />

    <div class="dma-order-head">
        <h2 class="dma-page-title">{proposal.id.slice(0, 8)}… · {proposal.title}</h2>
        <StatusText state={statusState('proposal', proposal.status)} text={statusLabel('proposal', proposal.status)} />
    </div>

    <p class="dma-order-hint">Payload hash (event_hash): <code>{proposal.payloadHash}</code></p>

    <div class="dma-council">
        <table class="dma-council-table">
            <thead><tr><th>ROOT KEY_ID</th><th>STATUS</th></tr></thead>
            <tbody>
                {#each proposal.council as m (m.keyId)}
                    <tr>
                        <td>{m.name}</td>
                        <td>{#if m.signed}<span class="dma-signed">✓ Terkumpul</span>{:else}<span class="dma-unsigned">○ Belum</span>{/if}</td>
                    </tr>
                {/each}
            </tbody>
        </table>
        <p class="dma-council-count">{proposal.council.filter((m) => m.signed).length}/{proposal.council.length} — threshold {proposal.threshold}-of-{proposal.totalCouncil}</p>
    </div>

    <div class="dma-form-actions">
        <Button variant="secondary" on:click={importSig}>Impor Signature</Button>
        <Button variant="ghost" on:click={reverify}>Verifikasi Ulang</Button>
        <Button variant="primary" disabled={!ready} title={ready ? '' : 'belum cukup tanda tangan'} on:click={apply}>Apply</Button>
    </div>
</div>

<style>
    @layer dlabsos.components {
        .dma-page { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); }
        .dma-page-title { margin: 0; font-size: var(--dlabsos-fs-lg); }
        .dma-order-head { display: flex; align-items: center; gap: var(--dlabsos-space-3); }
        .dma-order-hint { margin: 0; color: var(--dlabsos-text-muted); font-size: var(--dlabsos-fs-sm); }
        .dma-council { display: flex; flex-direction: column; gap: var(--dlabsos-space-1); }
        .dma-council-table { width: 100%; font-size: var(--dlabsos-fs-sm); }
        .dma-council-table th { text-align: left; padding: var(--dlabsos-space-1) var(--dlabsos-space-2); color: var(--dlabsos-text-muted); font-size: var(--dlabsos-fs-xs); text-transform: uppercase; border-bottom: 1px solid var(--dlabsos-divider); }
        .dma-council-table td { padding: var(--dlabsos-space-1) var(--dlabsos-space-2); border-bottom: 1px solid var(--dlabsos-divider); }
        .dma-council-table tbody tr:last-child td { border-bottom: none; }
        .dma-signed { color: var(--dlabsos-green); }
        .dma-unsigned { color: var(--dlabsos-text-muted); }
        .dma-council-count { margin: 0; font-size: var(--dlabsos-fs-xs); color: var(--dlabsos-text-muted); }
        .dma-form-actions { display: flex; flex-wrap: wrap; justify-content: flex-end; gap: var(--dlabsos-space-2); margin-top: var(--dlabsos-space-1); }
    }
</style>
