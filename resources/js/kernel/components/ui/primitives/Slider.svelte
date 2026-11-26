<!-- Slider: range input with `bind:value`, min/max/step; publishes --dlabsos-range-pct so the track fills up to the knob. @dlabsos/ui. -->
<script>
    export let value = 0;
    export let min = 0;
    export let max = 100;
    export let step = 1;
    export let disabled = false;
    export let id = undefined;

    $: pct = Number(max) > Number(min) ? Math.min(100, Math.max(0, ((Number(value) - Number(min)) / (Number(max) - Number(min))) * 100)) : 0;
</script>

<input
    {id}
    type="range"
    {min}
    {max}
    {step}
    {disabled}
    bind:value
    style:--dlabsos-range-pct={`${pct}%`}
    on:input
    on:change
/>

<style>
    @layer dlabsos.components {
    /* Track, knob and cursor come from the native baseline :where(input[type=range]); the component only adds full width. */
    input {
        width: 100%;
    }
    input:disabled {
        opacity: 0.5;
        cursor: not-allowed;
    }
    }
</style>
