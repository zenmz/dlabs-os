<!--
  RequestDetail — sisi Ops, READ-ONLY. Tak ada form root signer di sini
  sama sekali (dipindah ke DMarket Governance > Antrean Ops — root Council
  yang menandatangani, bukan ops). Timeline 3 tahap (lib/stages.js)
  menggambarkan alur diajukan -> ditinjau -> terbit. `pending` -> tombol
  buka Governance/batalkan. `issued` -> pubkey + event (TANPA secret seed,
  key sudah terenkripsi passphrase pemohon sejak "ajukan", lihat
  RequestForm.svelte). `failed` -> error_message + "Ajukan Ulang" (event
  `retry`, ditangani RequestQueue -> prefill wizard, TIDAK menyentuh backend).
-->
<script>
    import { createEventDispatcher } from 'svelte';
    import Copy from '@lucide/svelte/icons/copy';
    import { Button, Alert, StatusText, Breadcrumb, PropertyGrid, Timeline, Tag } from '@dlabsos/ui';
    import { useDmarketOps } from '../context.js';
    import { statusState, statusLabel } from '../lib/status.js';
    import { stagesFor } from '../lib/stages.js';
    import InfoTooltip from '@dlabsos/kernel/components/InfoTooltip.svelte';

    export let request;

    const { ctx, ops } = useDmarketOps();
    const dispatch = createEventDispatcher();

    let cancelling = false;

    function formatDate(epoch) {
        if (epoch >= 9999999999) return 'Tidak pernah kedaluwarsa';
        return new Date(epoch * 1000).toLocaleDateString('id-ID', { dateStyle: 'medium' });
    }

    function copy(text) {
        navigator.clipboard?.writeText(text);
        ctx?.ui?.toast?.({ message: 'Disalin.', variant: 'success' });
    }

    function openGovernance() {
        ctx?.openWindow?.({ pluginSlug: 'dmarket-governance', args: { focusRequestId: request.request_id } });
    }

    async function cancel() {
        cancelling = true;
        const ok = await ops.deleteRequest(request.request_id);
        cancelling = false;
        if (ok) dispatch('back');
    }

    // Field spesifik tipe dirender generik: `capabilities`/`quota` cuma ada
    // untuk operational-signer, dan mengindeksnya buta pada tipe lain bukan
    // pesan error melainkan crash render.
    function ringkasNilai(value) {
        if (Array.isArray(value)) return value.length ? value.join(', ') : '—';
        if (value === null || value === undefined || value === '') return '—';
        return String(value);
    }

    $: certFields = request.cert_fields ?? {};
    $: capabilities = Array.isArray(certFields.capabilities) ? certFields.capabilities : [];

    $: properties = [
        { key: 'cert_type', value: request.cert_type },
        { key: 'holder_pubkey', value: request.holder_pubkey },
        { key: 'product_scope', value: request.product_scope.join(', ') },
        ...Object.entries(certFields)
            .filter(([key]) => key !== 'capabilities')
            .map(([key, value]) => ({ key, value: ringkasNilai(value) })),
        { key: 'berlaku', value: `${formatDate(request.not_before)} — ${formatDate(request.not_after)}` },
        ...(request.holder_label ? [{ key: 'catatan', value: request.holder_label }] : []),
        { key: 'sumber', value: request.source },
    ];
</script>

<div class="dmo-detail">
    <Breadcrumb
        items={[{ label: 'Antrean' }, { label: request.cert_id }]}
        on:navigate={() => dispatch('back')}
    />

    <div class="dmo-detail-head">
        <h2 class="dmo-page-title">{request.cert_id}</h2>
        <StatusText state={statusState(request.status)} text={statusLabel(request.status)} />
        <span class="dmo-detail-spacer"></span>
        {#if request.status === 'pending'}
            <Button variant="ghost" disabled={cancelling} on:click={cancel}>
                {cancelling ? 'Membatalkan…' : 'Batalkan'}
            </Button>
        {/if}
    </div>

    <Timeline items={stagesFor(request)} />

    <div class="dmo-props">
        <h3 class="dmo-section-title">Rincian</h3>
        <PropertyGrid items={properties}>
            <svelte:fragment slot="value" let:item>
                {#if item.key === 'holder_pubkey'}
                    <span class="dmo-copy-row">
                        <code>{item.value}</code>
                        <button type="button" class="dmo-copy-btn" on:click={() => copy(item.value)}><Copy size={14} /></button>
                    </span>
                {:else if item.key === 'product_scope'}
                    {item.value}
                {:else}
                    {item.value}
                {/if}
            </svelte:fragment>
        </PropertyGrid>
        {#if capabilities.length}
            <div class="dmo-caps-row">
                <span class="dmo-hint">capabilities</span>
                {#each capabilities as cap (cap)}<Tag text={cap} />{/each}
            </div>
        {/if}
    </div>

    {#if request.status === 'issued'}
        <Alert variant="success" title="Cert diterbitkan">
            event {request.result.event_hash.slice(0, 10)}… — key operational signer kamu
            tetap terenkripsi di mesin ini (passphrase yang kamu set saat mengajukan),
            tak pernah ditampilkan mentah.
        </Alert>
    {:else if request.status === 'failed'}
        <Alert variant="danger" title="Gagal diterbitkan">
            {request.error_message}
        </Alert>
        <div class="dmo-form-actions">
            <Button variant="primary" on:click={() => dispatch('retry', request)}>Ajukan Ulang →</Button>
        </div>
    {:else}
        <div class="dmo-pending-status">
            <InfoTooltip text="Key operational signer kamu sudah dibuat & terenkripsi sejak diajukan. Cert baru benar-benar terbit setelah Root Council meninjau & menerbitkan request ini di DMarket Governance → Antrean Ops." />
        </div>
        <div class="dmo-form-actions">
            <Button variant="primary" on:click={openGovernance}>Buka DMarket Governance</Button>
        </div>
    {/if}
</div>

<style>
    @layer dlabsos.components {
        .dmo-detail { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); height: 100%; overflow: auto; }
        .dmo-detail-head { display: flex; align-items: center; gap: var(--dlabsos-space-3); }
        .dmo-detail-spacer { flex: 1; }
        .dmo-page-title { margin: 0; font-size: var(--dlabsos-fs-lg); }
        .dmo-section-title { margin: 0; font-size: var(--dlabsos-fs-xs); color: var(--dlabsos-text-muted); text-transform: uppercase; letter-spacing: 0.03em; }
        .dmo-props { display: flex; flex-direction: column; gap: var(--dlabsos-space-2); }
        .dmo-hint { color: var(--dlabsos-text-muted); font-size: var(--dlabsos-fs-xs); text-transform: uppercase; letter-spacing: 0.03em; }
        .dmo-caps-row { display: flex; align-items: center; gap: var(--dlabsos-space-2); flex-wrap: wrap; }
        .dmo-pending-status { margin: 0; display: flex; align-items: center; }
        .dmo-copy-row { display: flex; align-items: center; gap: var(--dlabsos-space-2); }
        .dmo-copy-btn { border: none; background: transparent; color: var(--dlabsos-text-muted); cursor: pointer; display: inline-flex; padding: var(--dlabsos-space-1); border-radius: var(--dlabsos-radius-sm); }
        .dmo-copy-btn:hover { color: var(--dlabsos-text); background: var(--dlabsos-surface-hover); }
        .dmo-form-actions { display: flex; justify-content: flex-end; gap: var(--dlabsos-space-2); margin-top: var(--dlabsos-space-1); }
    }
</style>
