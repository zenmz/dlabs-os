<!--
  CouncilOps — sisi "Root Council" (bootstrap + ajukan operasi). Admin hanya
  MENGAJUKAN proposal (ProposalForm), tak pernah menandatangani dengan hot key
  operational (invariant, lihat mockup 40-admin/50-root-operations.md). Root
  signing tetap CLI (governance:root:sign-share) — halaman ini tak pernah
  menandatangani. Lihat juga ProposalList.svelte utk sisi "Proposal".
-->
<script>
    import { onMount } from 'svelte';
    import { Button } from '@dlabsos/ui';
    import { useDmarketGovernance } from '../context.js';
    import ProposalForm from './ProposalForm.svelte';
    import RootBootstrap from './RootBootstrap.svelte';
    import InfoTooltip from '@dlabsos/kernel/components/InfoTooltip.svelte';

    const { ctx, admin } = useDmarketGovernance();

    let loading = $state(true);

    onMount(async () => {
        await admin.loadBootstrapStatus();
        loading = false;
    });

    const ROTATION_DISABLED_TITLE = 'Belum didukung — dual-threshold root rotation belum di-wire ke backend.';

    const OPS = [
        { kind: 'root-rotate', label: 'Rotasi Root Key', disabled: true },
        { kind: 'cert-issue', label: '+ OperationalSignerCert/ResellerCert' },
        { kind: 'cert-revoke', label: 'Revoke SignerCert' },
        { kind: 'root-rotate', label: 'Ubah Root Set', disabled: true },
        { kind: 'cascade-revoke', label: 'Cascade-all Reseller' },
    ];

    async function openProposalForm(op) {
        if (op.disabled) return;
        const proposal = await ctx.ui.dialog({ title: op.label, component: ProposalForm, props: { kind: op.kind, admin } });
        if (proposal) ctx?.ui?.toast?.('Proposal diajukan — cek tab Proposal untuk tanda tangan.');
    }
</script>

<div class="dma-page">
    <h2 class="dma-page-title">⚿ Root Operations</h2>

    {#if !loading && admin.bootstrapStatus && !admin.bootstrapStatus.bootstrapped}
        <RootBootstrap {admin} />
    {/if}

    <p class="dma-order-hint">
        Operasi yang bisa DIAJUKAN (apply butuh Root Council). Halaman ini tak pernah menandatangani.
        <InfoTooltip text="Tanda tangan root dilakukan offline oleh tiap holder, terpisah dari panel ini." />
    </p>
    <div class="dma-op-buttons">
        {#each OPS as op, i (i)}
            <Button variant="secondary" disabled={op.disabled} title={op.disabled ? ROTATION_DISABLED_TITLE : ''} on:click={() => openProposalForm(op)}>{op.label}</Button>
        {/each}
    </div>
</div>

<style>
    @layer dlabsos.components {
        .dma-page { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); height: 100%; }
        .dma-page-title { margin: 0; font-size: var(--dlabsos-fs-lg); display: flex; align-items: baseline; gap: var(--dlabsos-space-3); }
        .dma-order-hint { margin: 0; color: var(--dlabsos-text-muted); font-size: var(--dlabsos-fs-sm); }
        .dma-op-buttons { display: flex; flex-wrap: wrap; gap: var(--dlabsos-space-2); }
    }
</style>
