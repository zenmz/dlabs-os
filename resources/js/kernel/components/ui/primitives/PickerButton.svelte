<!--
  PickerButton — tombol pemilih konteks/entitas seragam (device switcher,
  workspace switcher, project selector). Mendukung indikator status/ikon,
  label utama, sublabel/badge, dan ikon chevron dropdown otomatis. @dlabsos/ui.
-->
<script>
    import { resolveIcon } from '../../icons.js';
    import ChevronDown from '@lucide/svelte/icons/chevron-down';
    import StatusDot from '../feedback/StatusDot.svelte';

    export let label = '';
    export let sublabel = '';
    export let badge = '';
    export let icon = null;
    export let status = null; // null | 'running' | 'success' | 'warn' | 'danger' | 'stopped' | 'neutral'
    export let chevron = true;
    export let open = false;
    export let size = 'sm'; // 'sm' | null
    export let disabled = false;

    let klass = '';
    export { klass as class };

    $: IconCmp = typeof icon === 'string' ? resolveIcon(icon) : icon;
</script>

<button
    type="button"
    class="dlabsos-picker-btn {klass}"
    class:sm={size === 'sm'}
    class:is-open={open}
    {disabled}
    aria-haspopup="menu"
    aria-expanded={open}
    on:click
    on:keydown
    {...$$restProps}
>
    {#if status}
        <span class="dlabsos-picker-status">
            <StatusDot state={status === 'online' ? 'running' : status === 'offline' ? 'stopped' : status} size="sm" />
        </span>
    {/if}

    {#if IconCmp}
        <span class="dlabsos-picker-icon">
            <svelte:component this={IconCmp} size={size === 'sm' ? 14 : 16} strokeWidth={1.8} />
        </span>
    {/if}

    <span class="dlabsos-picker-label">{label}</span>

    {#if sublabel || badge}
        <span class="dlabsos-picker-badge">{sublabel || badge}</span>
    {/if}

    {#if chevron}
        <span class="dlabsos-picker-chevron" class:rotate={open}>
            <ChevronDown size={size === 'sm' ? 13 : 15} strokeWidth={2} />
        </span>
    {/if}
</button>

<style>
    @layer dlabsos.components {
        .dlabsos-picker-btn {
            display: inline-flex;
            align-items: center;
            gap: 0.4rem;
            padding: 0.3rem 0.6rem;
            border-radius: var(--dlabsos-radius-md);
            border: 1px solid var(--dlabsos-panel-border);
            background: var(--dlabsos-panel-bg);
            color: var(--dlabsos-text);
            cursor: pointer;
            font-size: var(--dlabsos-fs-sm);
            font-family: inherit;
            white-space: nowrap;
            transition: all 0.15s ease;
            user-select: none;
        }

        .dlabsos-picker-btn:hover:not(:disabled) {
            background: var(--dlabsos-hover-bg);
            border-color: var(--dlabsos-panel-border-strong, var(--dlabsos-text-dim));
        }

        .dlabsos-picker-btn.is-open {
            border-color: var(--dlabsos-blue);
            background: rgb(var(--dlabsos-blue-rgb) / 0.08);
            color: var(--dlabsos-blue);
        }

        .dlabsos-picker-btn:disabled {
            opacity: 0.5;
            cursor: not-allowed;
        }

        .dlabsos-picker-status {
            display: inline-flex;
            align-items: center;
            justify-content: center;
            flex-shrink: 0;
        }

        .dlabsos-picker-icon {
            display: inline-flex;
            align-items: center;
            justify-content: center;
            color: var(--dlabsos-text-muted);
            flex-shrink: 0;
        }

        .dlabsos-picker-label {
            font-weight: 600;
            overflow: hidden;
            text-overflow: ellipsis;
        }

        .dlabsos-picker-badge {
            font-size: 0.65rem;
            font-weight: 500;
            padding: 0.1rem 0.35rem;
            border-radius: var(--dlabsos-radius-sm);
            background: var(--dlabsos-panel-bg-muted);
            color: var(--dlabsos-text-muted);
            border: 1px solid var(--dlabsos-panel-border);
            line-height: 1.2;
        }

        .dlabsos-picker-chevron {
            display: inline-flex;
            align-items: center;
            justify-content: center;
            color: var(--dlabsos-text-muted);
            transition: transform 0.2s ease;
            margin-left: 0.1rem;
            flex-shrink: 0;
        }

        .dlabsos-picker-chevron.rotate {
            transform: rotate(180deg);
        }

        /* Size: sm */
        .dlabsos-picker-btn.sm {
            padding: 0.22rem 0.5rem;
            font-size: 0.75rem;
            gap: 0.35rem;
        }
    }
</style>
