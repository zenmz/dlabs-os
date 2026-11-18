<!--
  DatePicker — pemilih tanggal/waktu. Membungkus <input type=date|datetime-local|
  time|month> native (andal, tanpa dependency berat) dengan style .dlabsos-input.
  bind:value (string ISO). @dlabsos/ui.
-->
<script>
    export let value = '';
    export let type = 'date'; // date | datetime-local | time | month
    export let min = undefined;
    export let max = undefined;
    export let disabled = false;
    export let invalid = false;
    export let size = 'md'; // 'sm' | 'md' | 'lg'
    export let id = undefined;
</script>

<input
    {id}
    {type}
    {min}
    {max}
    {disabled}
    class="w-full"
    class:sm={size === 'sm'}
    class:lg={size === 'lg'}
    class:is-invalid={invalid}
    bind:value
    on:change
/>

<style>
    @layer dlabsos.components {
    input.sm {
        height: var(--dlabsos-control-h-sm);
        padding: 0 var(--dlabsos-space-2);
        font-size: var(--dlabsos-fs-sm);
    }
    input.lg {
        height: var(--dlabsos-control-h-lg);
        padding: 0 var(--dlabsos-space-4);
        font-size: var(--dlabsos-fs-lg);
    }
    }
</style>
