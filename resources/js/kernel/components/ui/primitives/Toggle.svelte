<!-- Toggle: on/off switch with optional label; `bind:checked`. The native checkbox stays (visually hidden) for accessibility; extra attributes go to the input. Part of @dlabsos/ui. -->
<script>
    export let checked = false;
    export let label = '';
    export let disabled = false;
    export let id = undefined;
</script>

<label class="dlabsos-toggle" class:is-disabled={disabled}>
    <input {id} type="checkbox" {disabled} bind:checked on:change {...$$restProps} />
    <span class="dlabsos-toggle-track" class:is-on={checked}>
        <span class="dlabsos-toggle-knob"></span>
    </span>
    {#if label}<span>{label}</span>{:else}<slot />{/if}
</label>

<style>
    @layer dlabsos.components {
    input {
        position: absolute;
        width: 1px;
        height: 1px;
        opacity: 0;
        pointer-events: none;
    }

    /* Toggle switch. */
    .dlabsos-toggle {
        display: inline-flex;
        align-items: center;
        gap: var(--dlabsos-space-2);
        font-size: var(--dlabsos-fs-body);
        color: var(--dlabsos-text);
        cursor: pointer;
    }
    .dlabsos-toggle-track {
        position: relative;
        width: 2.2rem;
        height: 1.3rem;
        border-radius: var(--dlabsos-radius-full);
        background: var(--dlabsos-fill-secondary-hover);
        transition: background 0.15s;
        flex-shrink: 0;
    }
    .dlabsos-toggle-track.is-on { background: var(--dlabsos-blue); }
    .dlabsos-toggle-knob {
        position: absolute;
        top: 0.125rem;
        left: 0.125rem;
        width: 1.05rem;
        height: 1.05rem;
        border-radius: var(--dlabsos-radius-full);
        background: var(--dlabsos-knob);
        box-shadow: var(--dlabsos-knob-shadow);
        transition: transform 0.15s;
    }
    .dlabsos-toggle-track.is-on .dlabsos-toggle-knob { transform: translateX(0.9rem); }
    input:focus-visible + .dlabsos-toggle-track { box-shadow: 0 0 0 3px rgb(var(--dlabsos-blue-rgb) / 0.35); }
    .dlabsos-toggle.is-disabled { opacity: 0.5; cursor: not-allowed; }
    }
</style>
