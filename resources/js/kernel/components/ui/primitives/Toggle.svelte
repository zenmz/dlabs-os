<!--
  Toggle — switch on/off + label opsional. Membungkus atom .dlabsos-toggle
  (app.css). `bind:checked`. Input checkbox asli disembunyikan (visually hidden)
  demi aksesibilitas; track/knob visual mengikuti state. Atribut lain (mis.
  `aria-label` saat tanpa label teks, `name`) diteruskan ke input. @dlabsos/ui.
-->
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
        font-size: var(--dlabsos-fs-md);
        color: var(--dlabsos-text);
        cursor: pointer;
    }
    .dlabsos-toggle-track {
        position: relative;
        width: 2.2rem;
        height: 1.2rem;
        border-radius: var(--dlabsos-radius-full);
        background: var(--dlabsos-panel-border);
        transition: background 0.15s;
        flex-shrink: 0;
    }
    .dlabsos-toggle-track.is-on { background: var(--dlabsos-blue); }
    .dlabsos-toggle-knob {
        position: absolute;
        top: 0.15rem;
        left: 0.15rem;
        width: 0.9rem;
        height: 0.9rem;
        border-radius: var(--dlabsos-radius-full);
        background: var(--dlabsos-text-on-accent);
        transition: transform 0.15s;
    }
    .dlabsos-toggle-track.is-on .dlabsos-toggle-knob { transform: translateX(1rem); }
    .dlabsos-toggle.is-disabled { opacity: 0.5; cursor: not-allowed; }
    }
</style>
