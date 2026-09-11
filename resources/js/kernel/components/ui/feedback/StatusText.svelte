<!--
  StatusText — teks status berwarna semantik (running/stopped/dll). Membungkus
  atom .dlabsos-status-text (app.css). `state` sejajar dengan <StatusDot>:
  success/running/warn/danger/stopped/neutral. Teks via prop `text` atau slot.
  @dlabsos/ui.
-->
<script>
    export let state = 'neutral'; // success|running|warn|danger|stopped|neutral
    export let text = '';
    let className = '';
    export { className as class };
</script>

<span class="dlabsos-status-text is-{state} {className}" {...$$restProps}>
    {#if text}{text}{:else}<slot />{/if}
</span>
