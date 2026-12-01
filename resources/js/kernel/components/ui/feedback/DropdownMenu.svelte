<!--
  DropdownMenu — menu konteks yang dipicu oleh klik pada tombol/elemen trigger.
  Dibangun di atas bits-ui DropdownMenu (portal ke body + floating-ui + keyboard
  navigasi + collision detection otomatis).
  Slot `trigger` = tombol pemicu. Slot default = isi kustom, ATAU gunakan prop `items`.
  @dlabsos/ui.
-->
<script>
    import { DropdownMenu } from 'bits-ui';
    import { createEventDispatcher } from 'svelte';
    import { resolveIcon } from '../../icons.js';
    import Check from '@lucide/svelte/icons/check';
    import StatusDot from './StatusDot.svelte';

    export let items = [];
    export let open = false;
    export let side = 'bottom'; // top | right | bottom | left
    export let align = 'start'; // start | center | end
    export let sideOffset = 4;

    const dispatch = createEventDispatcher();

    function choose(item) {
        if (item.disabled) return;
        item.onSelect?.(item);
        dispatch('select', item);
        open = false;
    }
</script>

<DropdownMenu.Root bind:open>
    <DropdownMenu.Trigger class="dlabsos-dropdown-trigger">
        <slot name="trigger" />
    </DropdownMenu.Trigger>
    <DropdownMenu.Portal>
        <DropdownMenu.Content
            class="dlabsos-menu dlabsos-dropdown-content"
            {side}
            {align}
            {sideOffset}
            onOpenAutoFocus={(e) => e.preventDefault()}
        >
            {#if items && items.length}
                {#each items as item}
                    {#if item.separator}
                        <DropdownMenu.Separator class="dlabsos-menu-sep" />
                    {:else if item.header}
                        <div class="dlabsos-menu-item is-header" role="presentation">
                            <span>{item.label}</span>
                        </div>
                    {:else}
                        <DropdownMenu.Item
                            class="dlabsos-menu-item {item.danger ? 'is-danger' : ''} {item.selected ? 'is-selected' : ''} {item.disabled ? 'is-disabled' : ''}"
                            disabled={item.disabled}
                            onSelect={() => choose(item)}
                        >
                            {#if item.checked}
                                <Check size={14} strokeWidth={2} />
                            {:else if item.status}
                                <StatusDot state={item.status === 'online' ? 'running' : item.status === 'offline' ? 'stopped' : item.status} size="sm" />
                            {:else if item.icon}
                                <svelte:component this={typeof item.icon === 'string' ? resolveIcon(item.icon) : item.icon} size={14} strokeWidth={1.8} />
                            {/if}
                            <span class="dlabsos-dropdown-item-label">{item.label}</span>
                            {#if item.sublabel}
                                <span class="dlabsos-dropdown-item-sublabel">{item.sublabel}</span>
                            {/if}
                        </DropdownMenu.Item>
                    {/if}
                {/each}
            {/if}
            <slot />
        </DropdownMenu.Content>
    </DropdownMenu.Portal>
</DropdownMenu.Root>

<style>
    @layer dlabsos.components {
        :global(.dlabsos-dropdown-trigger) {
            display: inline-flex;
            border: none;
            background: transparent;
            padding: 0;
            cursor: pointer;
            outline: none;
        }

        :global(.dlabsos-dropdown-content) {
            z-index: 80;
            min-width: 12rem;
            max-height: 24rem;
            overflow-y: auto;
        }

        :global(.dlabsos-dropdown-item-label) {
            flex: 1;
            white-space: nowrap;
            overflow: hidden;
            text-overflow: ellipsis;
        }

        :global(.dlabsos-dropdown-item-sublabel) {
            font-size: var(--dlabsos-fs-xs);
            color: var(--dlabsos-text-dim);
            font-family: monospace;
            margin-left: 0.5rem;
        }
    }
</style>
