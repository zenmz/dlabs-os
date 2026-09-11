<!--
  OpsRequestSummary — pecahan dari OpsRequestDetail.svelte: field ringkasan
  read-only signing-request (cert_type, holder_pubkey, product_scope, dst).

  cert_type ditampilkan PALING ATAS: sejak antrean menampung 3 tipe, Root
  Council harus tahu apa yang ia tandatangani sebelum melihat detailnya.

  Field spesifik tipe dirender generik dari `cert_fields` — `capabilities`
  hanya ada untuk operational-signer, dan `.join()` di atas undefined bukan
  pesan error melainkan crash render.
-->
<script>
    export let request;

    function formatDate(epoch) {
        if (epoch >= 9999999999) return 'Tidak pernah kedaluwarsa';
        return new Date(epoch * 1000).toLocaleDateString('id-ID', { dateStyle: 'medium' });
    }

    function ringkasNilai(value) {
        if (Array.isArray(value)) return value.length ? value.join(', ') : '—';
        if (value === null || value === undefined || value === '') return '—';
        return String(value);
    }

    $: certFieldEntries = Object.entries(request.cert_fields ?? {});
</script>

<div class="dmg-detail-fields">
    <div><span class="dmg-hint">cert_type</span> <strong>{request.cert_type}</strong></div>
    <div><span class="dmg-hint">holder_pubkey</span> <code>{request.holder_pubkey}</code></div>
    <div><span class="dmg-hint">product_scope</span> {request.product_scope.join(', ')}</div>
    {#each certFieldEntries as [key, value] (key)}
        <div><span class="dmg-hint">{key}</span> {ringkasNilai(value)}</div>
    {/each}
    <div><span class="dmg-hint">berlaku</span> {formatDate(request.not_before)} — {formatDate(request.not_after)}</div>
    {#if request.holder_label}<div><span class="dmg-hint">catatan pemohon</span> {request.holder_label}</div>{/if}
</div>

<style>
    @layer dlabsos.components {
        .dmg-detail-fields { display: flex; flex-direction: column; gap: var(--dlabsos-space-1); font-size: var(--dlabsos-fs-sm); }
        .dmg-hint { color: var(--dlabsos-text-muted); font-size: var(--dlabsos-fs-xs); text-transform: uppercase; letter-spacing: 0.03em; margin-right: var(--dlabsos-space-2); }
    }
</style>
