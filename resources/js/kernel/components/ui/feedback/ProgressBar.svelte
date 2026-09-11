<!--
  ProgressBar — bilah progres. Membungkus atom .dlabsos-progress* (app.css).
  `value` 0–100; `indeterminate` untuk progres tak diketahui (animasi geser).
  @dlabsos/ui.
-->
<script>
    export let value = 0;
    export let indeterminate = false;

    $: pct = Math.min(100, Math.max(0, value));
</script>

<div class="dlabsos-progress" role="progressbar" aria-valuenow={indeterminate ? undefined : pct} aria-valuemin="0" aria-valuemax="100">
    <div
        class="dlabsos-progress-fill"
        class:is-indeterminate={indeterminate}
        style={indeterminate ? '' : `width: ${pct}%`}
    ></div>
</div>

<style>
    @layer dlabsos.components {
    .dlabsos-progress {
        width: 100%;
        height: 0.4rem;
        border-radius: var(--dlabsos-radius-full);
        background: var(--dlabsos-panel-border);
        overflow: hidden;
    }
    .dlabsos-progress-fill {
        height: 100%;
        background: var(--dlabsos-blue);
        border-radius: inherit;
        transition: width 0.2s;
    }
    .dlabsos-progress-fill.is-indeterminate {
        width: 35% !important;
        animation: dlabsos-progress-slide 1.1s ease-in-out infinite;
    }
    @keyframes dlabsos-progress-slide {
        0% { transform: translateX(-120%); }
        100% { transform: translateX(320%); }
    }
    }
</style>
