<!--
  Popover — panel mengambang non-modal yang di-anchor ke pemicu (beda dari Menu &
  dari Dialog modal). Dibangun di atas primitive bits-ui (sudah dependency core;
  a11y + positioning + click-outside GRATIS, termasuk portal ke <body> + collision
  detection — konten TIDAK kepotong overflow:hidden/overflow-y:auto ancestor
  manapun, beda dari popup `position:absolute` bikinan sendiri). Pemicu di slot
  `trigger`, isi di slot default. bind:open, side, align. @dlabsos/ui.
-->
<script>
    import { Popover } from 'bits-ui';

    export let open = false;
    export let side = 'bottom'; // top | right | bottom | left
    export let align = 'center'; // start | center | end
</script>

<Popover.Root bind:open>
    <Popover.Trigger class="dlabsos-popover-trigger">
        <slot name="trigger" />
    </Popover.Trigger>
    <Popover.Portal>
        <Popover.Content class="dlabsos-popover-content" {side} {align} sideOffset={6}>
            <slot />
        </Popover.Content>
    </Popover.Portal>
</Popover.Root>

<style>
    @layer dlabsos.components {
        :global(.dlabsos-popover-trigger) {
            display: inline-flex;
            border: none;
            background: transparent;
            padding: 0;
            color: inherit;
            cursor: pointer;
        }

        /* Konten dirender via bits-ui Portal (pindah ke <body>) → di luar template
           komponen ini, jadi selektor harus :global agar tidak dipangkas. */
        :global(.dlabsos-popover-content) {
            background: var(--dlabsos-panel-bg);
            border: 1px solid var(--dlabsos-panel-border);
            border-radius: var(--dlabsos-radius-md);
            box-shadow: var(--dlabsos-shadow-md);
            padding: var(--dlabsos-space-3);
            font-size: var(--dlabsos-fs-sm);
            color: var(--dlabsos-text);
            max-width: 20rem;
            z-index: 70;
        }
    }
</style>
