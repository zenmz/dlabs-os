<!--
  Slider — input range. Membungkus atom .dlabsos-slider (app.css). `bind:value`
  dengan min/max/step. @dlabsos/ui.
-->
<script>
    export let value = 0;
    export let min = 0;
    export let max = 100;
    export let step = 1;
    export let disabled = false;
    export let id = undefined;
</script>

<input
    {id}
    type="range"
    {min}
    {max}
    {step}
    {disabled}
    bind:value
    on:input
    on:change
/>

<style>
    @layer dlabsos.components {
    /* accent-color brand & cursor sudah dari baseline native :where(input[type=range]);
       komponen hanya menambah lebar penuh. */
    input {
        width: 100%;
    }
    input:disabled {
        opacity: 0.5;
        cursor: not-allowed;
    }
    }
</style>
