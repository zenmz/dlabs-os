<script>
    // Icon + color of outgoing message status: ONE source of truth. 'queued' (peer not connected) ≠ 'sent'; 'failed' is clickable to resend.
    import { Icon } from '@dlabsos/ui';
    import { scopedT } from '@dlabsos/i18n';
    const t = scopedT('dchat');

    export let status = 'sent'; // sending|sent|delivered|read|queued|failed
    export let onRetry = null;
    export let peerName = ''; // 1:1 only; a group has no single peer to wait for

    $: MAP = {
        sending: { icon: 'loader', label: $t('ui.status.sending') },
        sent: { icon: 'check', label: $t('ui.status.sent') },
        delivered: { icon: 'check-check', label: $t('ui.status.delivered') },
        read: { icon: 'check-check', label: $t('ui.status.read') },
        queued: { icon: 'clock', label: peerName ? $t('ui.status.queuedFor', { name: peerName }) : $t('ui.status.queued') },
        failed: { icon: 'circle-alert', label: $t('ui.status.failed') },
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
