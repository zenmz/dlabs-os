<!--
  Icon — render ikon dari key semantik (icons.js) atau komponen Lucide langsung.
  Menjaga plugin/widget tak import ikon Lucide ad-hoc & tak pakai emoji lintas
  platform. `name` = string key atau komponen. @dlabsos/ui.
-->
<script>
    import { resolveIcon } from '../../icons.js';

    export let name = null;
    export let size = 16;
    export let strokeWidth = 1.8;

    $: Cmp = typeof name === 'string' ? resolveIcon(name) : name;
</script>

{#if Cmp}<svelte:component this={Cmp} {size} {strokeWidth} />{/if}
