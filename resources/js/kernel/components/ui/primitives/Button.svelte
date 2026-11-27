<!-- Button: the single source of button styling in the design system. `variant`, `size`, `iconOnly`, `round` (pill/circle), `icon`, `loading`, `wrap`, `pressed` (toggle with aria-pressed); `as="span"` is required in DropdownMenu/Popover `trigger` slots (a button inside a button is invalid). Extra attributes go via $$restProps; click is forwarded. Part of @dlabsos/ui. -->
<script>
    import { resolveIcon } from '../../icons.js';
    import Spinner from '../feedback/Spinner.svelte';

    export let variant = 'default'; // default|primary|secondary|ghost|danger|danger-outline|warn|dashed
    export let size = 'md'; // 'sm' | 'md' | 'lg' (null is treated as 'md')
    export let icon = null;
    export let iconOnly = false;
    export let round = false;
    export let type = 'button';
    export let disabled = false;
    export let loading = false;
    export let wrap = false; // false = inline/nowrap; true or class .wrap / .whitespace-normal for multiline
    export let pressed = undefined; // undefined | true | false
    export let as = 'button'; // 'button' | 'span'

    // Caller layout class (margin/width), merged with .dlabsos-btn; parent scoped rules styling it need :global(...).
    let klass = '';
    export { klass as class };

    $: IconCmp = typeof icon === 'string' ? resolveIcon(icon) : icon;
</script>

{#if as === 'span'}
    <span
        class="dlabsos-btn {klass}"
        class:primary={variant === 'primary'}
        class:secondary={variant === 'secondary'}
        class:ghost={variant === 'ghost'}
        class:danger={variant === 'danger'}
        class:danger-outline={variant === 'danger-outline'}
        class:warn={variant === 'warn'}
        class:dashed={variant === 'dashed'}
        class:icon-only={iconOnly}
        class:round={round}
        class:sm={size === 'sm'}
        class:lg={size === 'lg'}
        class:wrap={wrap}
        class:is-pressed={pressed === true}
        class:is-disabled={disabled || loading}
        {...$$restProps}
    >
        {#if loading}
            <Spinner size={size === 'sm' ? 12 : size === 'lg' ? 16 : 14} />
        {:else if IconCmp}
            <svelte:component this={IconCmp} size={size === 'sm' ? 13 : size === 'lg' ? 17 : 15} strokeWidth={1.8} />
        {/if}
        <slot />
    </span>
{:else}
    <button
        class="dlabsos-btn {klass}"
        class:primary={variant === 'primary'}
        class:secondary={variant === 'secondary'}
        class:ghost={variant === 'ghost'}
        class:danger={variant === 'danger'}
        class:danger-outline={variant === 'danger-outline'}
        class:warn={variant === 'warn'}
        class:dashed={variant === 'dashed'}
        class:icon-only={iconOnly}
        class:round={round}
        class:sm={size === 'sm'}
        class:lg={size === 'lg'}
        class:wrap={wrap}
        class:is-pressed={pressed === true}
        {type}
        disabled={disabled || loading}
        aria-pressed={pressed === undefined ? undefined : !!pressed}
        {...$$restProps}
        on:click
        on:mousedown
        on:dblclick
        on:mouseenter
        on:mouseleave
        on:focus
        on:blur
    >
        {#if loading}
            <Spinner size={size === 'sm' ? 12 : size === 'lg' ? 16 : 14} />
        {:else if IconCmp}
            <svelte:component this={IconCmp} size={size === 'sm' ? 13 : size === 'lg' ? 17 : 15} strokeWidth={1.8} />
        {/if}
        <slot />
    </button>
{/if}

<style>
    @layer dlabsos.components {
    .dlabsos-btn {
        box-sizing: border-box;
        display: inline-flex;
        align-items: center;
        justify-content: center;
        gap: var(--dlabsos-space-2);
        height: var(--dlabsos-control-h-md);
        white-space: nowrap;
        flex-shrink: 0;
        border: 1px solid var(--dlabsos-panel-border);
        background: var(--dlabsos-panel-bg);
        color: var(--dlabsos-text);
        border-radius: var(--dlabsos-radius-md);
        padding: 0 var(--dlabsos-space-3);
        cursor: pointer;
        font-size: var(--dlabsos-fs-md);
        line-height: 1.25;
        font-family: inherit;
    }

    .wrap {
        white-space: normal;
    }

    .dlabsos-btn:disabled,
    .dlabsos-btn.is-disabled {
        opacity: 0.5;
        cursor: not-allowed;
    }

    /* Two classes, so a pressed toggle still shows on variants declared below (ghost, secondary…). */
    .dlabsos-btn.is-pressed {
        background: rgb(var(--dlabsos-blue-rgb) / 0.14);
        color: var(--dlabsos-blue);
    }

    .primary {
        border-color: rgb(var(--dlabsos-blue-rgb) / 0.4);
        background: var(--dlabsos-blue);
        color: var(--dlabsos-text-on-accent);
    }

    .secondary {
        border-color: transparent;
        background: var(--dlabsos-fill-secondary);
        color: var(--dlabsos-text);
    }

    .secondary:not(:disabled, .is-disabled):hover {
        background: var(--dlabsos-fill-secondary-hover);
    }

    .ghost {
        border-color: transparent;
        background: transparent;
        color: var(--dlabsos-text-muted);
    }

    .danger {
        border-color: rgb(var(--dlabsos-danger-rgb) / 0.4);
        background: var(--dlabsos-danger);
        color: var(--dlabsos-text-on-accent);
    }

    /* Outline (transparent) danger, unlike the solid .danger. */
    .danger-outline {
        border-color: rgb(var(--dlabsos-danger-rgb) / 0.3);
        background: transparent;
        color: var(--dlabsos-danger);
    }

    .warn {
        border-color: rgb(var(--dlabsos-warn-rgb) / 0.4);
        background: var(--dlabsos-warn);
        color: var(--dlabsos-text-on-accent);
    }

    /* Dashed "add" button. */
    .dashed {
        border-style: dashed;
        border-color: var(--dlabsos-panel-border);
        background: transparent;
        color: var(--dlabsos-text-muted);
    }

    /* Square icon button (padding 0, size follows the control scale). */
    .icon-only {
        padding: 0;
        width: var(--dlabsos-control-h-md);
        height: var(--dlabsos-control-h-md);
    }

    .round {
        border-radius: var(--dlabsos-radius-full);
    }

    .sm {
        height: var(--dlabsos-control-h-sm);
        padding: 0 var(--dlabsos-space-2);
        font-size: var(--dlabsos-fs-sm);
    }
    .sm.icon-only {
        padding: 0;
        width: var(--dlabsos-control-h-sm);
        height: var(--dlabsos-control-h-sm);
    }

    .lg {
        height: var(--dlabsos-control-h-lg);
        padding: 0 var(--dlabsos-space-4);
        font-size: var(--dlabsos-fs-lg);
    }
    .lg.icon-only {
        padding: 0;
        width: var(--dlabsos-control-h-lg);
        height: var(--dlabsos-control-h-lg);
    }
    }
</style>
