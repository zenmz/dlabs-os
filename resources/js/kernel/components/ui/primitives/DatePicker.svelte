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
    export let id = undefined;
</script>

<input
    {id}
    {type}
    {min}
    {max}
    {disabled}
    class="w-full"
    class:is-invalid={invalid}
    bind:value
    on:change
/>
