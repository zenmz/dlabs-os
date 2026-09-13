<script>
    // Ikon + warna status pesan keluar — SATU sumber kebenaran. Kejujuran P2P: 'queued'
    // (peer tak terhubung) ≠ 'sent'; 'failed' tidak ditelan diam → bisa diklik kirim ulang.
    import { Icon } from '@dlabsos/ui';

    export let status = 'sent'; // sending|sent|delivered|read|queued|failed
    export let onRetry = null;

    const MAP = {
        sending: { icon: 'loader', label: 'Mengirim' },
        sent: { icon: 'check', label: 'Terkirim' },
        delivered: { icon: 'check-check', label: 'Sampai' },
        read: { icon: 'check-check', label: 'Dibaca' },
        queued: { icon: 'clock', label: 'Menunggu peer terhubung' },
        failed: { icon: 'circle-alert', label: 'Gagal — kirim ulang' },
    };
    $: meta = MAP[status] || MAP.sent;
</script>

{#if status === 'failed' && onRetry}
    <button class="dcv-status is-failed" title={meta.label} aria-label={meta.label} on:click={onRetry}>
        <Icon name="circle-alert" size={13} />
    </button>
{:else}
    <span
        class="dcv-status"
        class:is-read={status === 'read'}
        class:is-spin={status === 'sending'}
        class:is-queued={status === 'queued'}
        title={meta.label}
        aria-label={meta.label}
    >
        <Icon name={meta.icon} size={13} />
    </span>
{/if}

<style>
    @layer dlabsos.components {
        .dcv-status { display: inline-flex; align-items: center; flex-shrink: 0; color: var(--dlabsos-text-muted); opacity: 0.8; line-height: 0; }
        .dcv-status.is-read { color: var(--dcv-violet, var(--dlabsos-blue)); opacity: 1; }
        .dcv-status.is-queued { color: var(--dcv-idle, var(--dlabsos-warn, var(--dlabsos-text-muted))); }
        button.dcv-status { border: none; background: transparent; padding: 0; cursor: pointer; color: var(--dlabsos-danger); opacity: 1; }
        .dcv-status.is-spin :global(svg) { animation: dcv-spin 0.9s linear infinite; }
        @keyframes dcv-spin { to { transform: rotate(360deg); } }
        @media (prefers-reduced-motion: reduce) { .dcv-status.is-spin :global(svg) { animation: none; } }
    }
</style>
