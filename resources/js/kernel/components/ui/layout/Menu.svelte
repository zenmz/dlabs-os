<!--
  Menu — daftar aksi (dropdown/konteks). Membungkus atom .dlabsos-menu* (app.css).
  `items` = array { label, icon?, danger?, separator?, onSelect?, header?, checked?, selected? }.
    header   → judul non-interaktif (tebal, tak bisa diklik).
    checked  → tampilkan ✓ di depan (ala menu toggle macOS).
    selected → item ter-highlight solid biru (pilihan aktif), beda dari hover tint.
  Meniru gaya kernel ContextMenu tapi sebagai primitive reusable (konsumen mengatur
  posisi/anchor sendiri). Untuk SUBMENU bersarang pakai <ContextMenu> (butuh floating
  positioning) — Menu adalah daftar statis tanpa layer mengambang. Emit 'select'. @dlabsos/ui.
-->
<script>
    import { createEventDispatcher } from 'svelte';
    import { resolveIcon } from '../../icons.js';
    import Check from '@lucide/svelte/icons/check';

    export let items = [];

    const dispatch = createEventDispatcher();
    function choose(item) {
        item.onSelect?.(item);
        dispatch('select', item);
    }
</script>

<div class="dlabsos-menu" role="menu">
    {#each items as item}
        {#if item.separator}
            <div class="dlabsos-menu-sep"></div>
        {:else if item.header}
            <div class="dlabsos-menu-item is-header" role="presentation">
                {#if item.checked}<Check size={14} strokeWidth={2} />{/if}
                <span>{item.label}</span>
            </div>
        {:else}
            <button
                class="dlabsos-menu-item"
                class:is-danger={item.danger}
                class:is-selected={item.selected}
                role="menuitem"
                type="button"
                on:click={() => choose(item)}
            >
                {#if item.checked}
                    <Check size={14} strokeWidth={2} />
                {:else if item.icon}
                    <svelte:component this={typeof item.icon === 'string' ? resolveIcon(item.icon) : item.icon} size={14} strokeWidth={1.8} />
                {/if}
                <span>{item.label}</span>
            </button>
        {/if}
    {/each}
</div>
