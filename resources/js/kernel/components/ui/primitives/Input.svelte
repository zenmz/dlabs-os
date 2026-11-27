<!-- Input: single-line text field; look comes from the native baseline, this adds full width plus invalid/sm variants. `bind:value`, `invalid`, `size`, `icon` (registry key or Lucide component; wraps in `.dlabsos-input-icon`), `variant="bare"|"pill"|"glass"`, `bind:el`; other attributes pass via $$restProps (needed for native <form> semantics). @dlabsos/ui. -->
<script>
    import { resolveIcon } from '../../icons.js';

    export let value = '';
    export let type = 'text';
    export let placeholder = '';
    export let disabled = false;
    export let invalid = false;
    export let size = 'md'; // 'sm' | 'md' | 'lg'
    export let id = undefined;
    export let icon = null; // string key or Lucide component
    export let variant = 'default'; // default | bare | pill | glass
    export let el = null;

    $: IconCmp = typeof icon === 'string' ? resolveIcon(icon) : icon;
</script>

{#if IconCmp}
    <div class="dlabsos-input-icon" class:sm={size === 'sm'} class:lg={size === 'lg'} class:is-pill={variant === 'pill'} class:is-glass={variant === 'glass'}>
        <svelte:component this={IconCmp} size={size === 'sm' ? 13 : size === 'lg' ? 16 : 14} strokeWidth={1.8} />
        <input
            {id}
            {type}
            {placeholder}
            {disabled}
            class:sm={size === 'sm'}
            class:lg={size === 'lg'}
            class:bare={variant === 'bare'}
            class:invalid
            {...$$restProps}
            bind:value
            bind:this={el}
            on:input
            on:change
            on:keydown
            on:focus
            on:blur
        />
    </div>
{:else}
    <input
        {id}
        {type}
        {placeholder}
        {disabled}
        class:sm={size === 'sm'}
        class:lg={size === 'lg'}
        class:bare={variant === 'bare'}
        class:is-pill={variant === 'pill'}
        class:is-glass={variant === 'glass'}
        class:invalid
        {...$$restProps}
        bind:value
        bind:this={el}
        on:input
        on:change
        on:keydown
        on:focus
        on:blur
    />
{/if}

<style>
    @layer dlabsos.components {
    input {
        width: 100%;
        box-sizing: border-box;
    }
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
    input.bare {
        border-color: transparent;
        background: transparent;
        box-shadow: none;
        font: inherit;
        color: inherit;
        padding-inline: var(--dlabsos-space-1);
    }
    input.bare:hover {
        background: var(--dlabsos-panel-bg-muted);
    }
    input.bare:focus-visible {
        background: var(--dlabsos-panel-bg-muted);
        outline: 1px solid var(--dlabsos-blue);
        box-shadow: none;
    }
    input.invalid {
        border-color: rgb(var(--dlabsos-danger-rgb) / 0.6);
    }
    }
</style>
