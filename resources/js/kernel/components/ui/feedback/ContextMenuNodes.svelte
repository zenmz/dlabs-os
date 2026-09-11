<!--
  Penyaji item ContextMenu (internal — TIDAK diekspor barrel). Dipisah dari
  ContextMenu.svelte supaya submenu bisa rekursif via <svelte:self> TANPA
  membungkus ulang ContextMenu.Root (rekursi hanya di level daftar item;
  ContextMenu.Sub tetap membaca context dari Root leluhur). Kontrak item:
  { label, icon?, danger?, separator?, header?, checked?, selected?, submenu?, onSelect? }.
-->
<script>
    import { ContextMenu } from 'bits-ui';
    import { resolveIcon } from '../../icons.js';
    import Check from '@lucide/svelte/icons/check';
    import ChevronRight from '@lucide/svelte/icons/chevron-right';

    export let items = [];
    export let choose;
</script>

{#each items as item}
    {#if item.separator}
        <ContextMenu.Separator class="dlabsos-menu-sep" />
    {:else if item.header}
        <div class="dlabsos-menu-item is-header" role="presentation">
            {#if item.checked}<Check size={14} strokeWidth={2} />{/if}
            <span>{item.label}</span>
        </div>
    {:else if item.submenu}
        <ContextMenu.Sub>
            <ContextMenu.SubTrigger class="dlabsos-menu-item {item.danger ? 'is-danger' : ''}">
                {#if item.checked}
                    <Check size={14} strokeWidth={2} />
                {:else if item.icon}
                    <svelte:component this={typeof item.icon === 'string' ? resolveIcon(item.icon) : item.icon} size={14} strokeWidth={1.8} />
                {/if}
                <span>{item.label}</span>
                <ChevronRight size={14} strokeWidth={1.8} class="dlabsos-menu-chevron" />
            </ContextMenu.SubTrigger>
            <ContextMenu.SubContent class="dlabsos-menu">
                <svelte:self items={item.submenu} {choose} />
            </ContextMenu.SubContent>
        </ContextMenu.Sub>
    {:else}
        <ContextMenu.Item
            class="dlabsos-menu-item {item.danger ? 'is-danger' : ''} {item.selected ? 'is-selected' : ''}"
            onSelect={() => choose(item)}
        >
            {#if item.checked}
                <Check size={14} strokeWidth={2} />
            {:else if item.icon}
                <svelte:component this={typeof item.icon === 'string' ? resolveIcon(item.icon) : item.icon} size={14} strokeWidth={1.8} />
            {/if}
            <span>{item.label}</span>
        </ContextMenu.Item>
    {/if}
{/each}
