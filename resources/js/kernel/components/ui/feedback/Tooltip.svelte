<!--
  Tooltip — pembungkus tooltip generik untuk elemen apa pun (beda dari InfoTooltip
  yang khusus ikon "?"). Dibangun di atas primitive bits-ui (sudah dependency core)
  supaya positioning + a11y (focus/escape) tak ditulis manual. Taruh elemen pemicu
  di slot default; teks tooltip via prop `text`. @dlabsos/ui.
-->
<script>
    import { Tooltip } from 'bits-ui';

    export let text = '';
    export let side = 'top'; // top | right | bottom | left
</script>

<Tooltip.Provider delayDuration={200}>
    <Tooltip.Root>
        <Tooltip.Trigger class="dlabsos-tooltip-trigger">
            <slot />
        </Tooltip.Trigger>
        <Tooltip.Portal>
            <Tooltip.Content class="dlabsos-tooltip-content" {side} sideOffset={6}>
                {text}
            </Tooltip.Content>
        </Tooltip.Portal>
    </Tooltip.Root>
</Tooltip.Provider>

<style>
    @layer dlabsos.components {
    :global(.dlabsos-tooltip-trigger) {
        display: inline-flex;
        border: none;
        background: transparent;
        padding: 0;
        color: inherit;
        cursor: inherit;
    }
    :global(.dlabsos-tooltip-content) {
        background: var(--dlabsos-panel-bg);
        color: var(--dlabsos-text);
        border: 1px solid var(--dlabsos-panel-border);
        border-radius: var(--dlabsos-radius-sm);
        padding: 0.35rem 0.55rem;
        font-size: var(--dlabsos-fs-xs);
        line-height: 1.35;
        max-width: 16rem;
        box-shadow: var(--dlabsos-shadow-md);
        z-index: 60;
    }
    }
</style>
