<script>
    export let text = '';
    export let label = '';
</script>

<!-- Marks peer text as data: no primitive says "untrusted content" (ai-chat nfr-07). -->
<div class="peer-text" role="note" aria-label={label}>
    {#if label}<span class="peer-text-label">{label}</span>{/if}
    <p>{text}</p>
</div>

<style>
    .peer-text {
        border-left: 3px solid var(--dlabsos-border);
        background: var(--dlabsos-bg);
        border-radius: var(--dlabsos-radius-sm);
        padding: 0.4rem 0.6rem;
    }
    .peer-text-label {
        display: block;
        font-size: 0.75rem;
        color: var(--dlabsos-text-muted);
        margin-bottom: 0.2rem;
    }
    .peer-text p {
        margin: 0;
        white-space: pre-wrap;
        overflow-wrap: anywhere;
        color: var(--dlabsos-text);
    }
</style>
