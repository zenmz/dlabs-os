<!--
  Wizard — indikator langkah multi-step (step dot + label + konektor). Membungkus
  atom .dlabsos-wizard*. steps = string[] atau { label }[]. `current` = index
  0-based (bind). Langkah < current = done (hijau), = current = active (biru).
  Konten tiap langkah diurus konsumen. @dlabsos/ui.
-->
<script>
    export let steps = [];
    export let current = 0;

    $: normalized = steps.map((s) => (typeof s === 'object' && s !== null ? s.label : s));
</script>

<div class="dlabsos-wizard">
    {#each normalized as label, i}
        <div class="dlabsos-wizard-step" class:is-active={i === current} class:is-done={i < current}>
            <span class="dlabsos-wizard-dot">{i < current ? '✓' : i + 1}</span>
            <span class="dlabsos-wizard-label">{label}</span>
        </div>
        {#if i < normalized.length - 1}
            <span class="dlabsos-wizard-connector"></span>
        {/if}
    {/each}
</div>

<style>
    @layer dlabsos.components {
        /* Wizard — indikator langkah horizontal. */
        .dlabsos-wizard { display: flex; align-items: center; gap: 0; }
        .dlabsos-wizard-step { display: flex; align-items: center; gap: var(--dlabsos-space-2); }
        .dlabsos-wizard-dot {
            display: inline-flex;
            align-items: center;
            justify-content: center;
            width: 1.5rem;
            height: 1.5rem;
            border-radius: var(--dlabsos-radius-full);
            border: 1px solid var(--dlabsos-panel-border);
            background: var(--dlabsos-panel-bg);
            color: var(--dlabsos-text-muted);
            font-size: var(--dlabsos-fs-xs);
            font-weight: 700;
            flex-shrink: 0;
        }
        .dlabsos-wizard-step.is-active .dlabsos-wizard-dot { border-color: var(--dlabsos-blue); background: var(--dlabsos-blue); color: var(--dlabsos-text-on-accent); }
        .dlabsos-wizard-step.is-done .dlabsos-wizard-dot { border-color: var(--dlabsos-green); background: var(--dlabsos-green); color: var(--dlabsos-text-on-accent); }
        .dlabsos-wizard-label { font-size: var(--dlabsos-fs-sm); color: var(--dlabsos-text-muted); }
        .dlabsos-wizard-step.is-active .dlabsos-wizard-label { color: var(--dlabsos-text); font-weight: 600; }
        .dlabsos-wizard-connector { flex: 1; height: 1px; min-width: 1.2rem; background: var(--dlabsos-divider); margin: 0 var(--dlabsos-space-2); }
    }
</style>
