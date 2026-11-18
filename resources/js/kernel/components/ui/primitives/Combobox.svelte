<!--
  Combobox — Select dengan pencarian/filter, di atas bits-ui Combobox (portal + a11y
  + keyboard). Membungkus atom .dlabsos-combobox* + daftar pakai .dlabsos-menu.
  options = string[] | {value,label}[]. bind:value. Emit 'change'. @dlabsos/ui.
-->
<script>
    import { Combobox } from 'bits-ui';
    import { createEventDispatcher } from 'svelte';
    import ChevronsUpDown from '@lucide/svelte/icons/chevrons-up-down';
    import { t } from '../../../lib/i18n/index.js';

    export let options = [];
    export let value = '';
    export let placeholder = null;
    export let size = 'md'; // 'sm' | 'md' | 'lg'

    const dispatch = createEventDispatcher();
    let search = '';

    $: normalized = options.map((o) =>
        typeof o === 'object' && o !== null ? { value: o.value, label: o.label ?? o.value } : { value: o, label: String(o) }
    );
    $: filtered = search ? normalized.filter((o) => o.label.toLowerCase().includes(search.toLowerCase())) : normalized;
</script>

<Combobox.Root type="single" bind:value items={normalized} onValueChange={(v) => dispatch('change', v)}>
    <div class="dlabsos-combobox" class:sm={size === 'sm'} class:lg={size === 'lg'}>
        <Combobox.Input class="dlabsos-combobox-input w-full" placeholder={placeholder ?? $t('ui.combobox.placeholder')} oninput={(e) => (search = e.currentTarget.value)} />
        <Combobox.Trigger class="dlabsos-combobox-trigger" aria-label={$t('ui.combobox.open')}>
            <ChevronsUpDown size={size === 'sm' ? 12 : size === 'lg' ? 16 : 14} strokeWidth={1.8} />
        </Combobox.Trigger>
    </div>
    <Combobox.Portal>
        <Combobox.Content class="dlabsos-menu dlabsos-combobox-content" sideOffset={4}>
            {#each filtered as opt (opt.value)}
                <Combobox.Item class="dlabsos-menu-item" value={opt.value} label={opt.label}>
                    {opt.label}
                </Combobox.Item>
            {:else}
                <div class="dlabsos-empty">{$t('ui.combobox.empty')}</div>
            {/each}
        </Combobox.Content>
    </Combobox.Portal>
</Combobox.Root>

<style>
    @layer dlabsos.components {
    /* Wrapper ada di template komponen ini → selektor scoped biasa. */
    .dlabsos-combobox { position: relative; display: flex; align-items: center; }
    /* Input, trigger, dan content dirender oleh komponen bits-ui (bukan elemen di
       template ini; content bahkan via Portal) → :global agar tidak dipangkas. */
    :global(.dlabsos-combobox-input) { padding-right: 1.9rem; }
    .dlabsos-combobox.sm :global(.dlabsos-combobox-input) {
        height: var(--dlabsos-control-h-sm);
        padding-inline-start: var(--dlabsos-space-2);
        font-size: var(--dlabsos-fs-sm);
    }
    .dlabsos-combobox.lg :global(.dlabsos-combobox-input) {
        height: var(--dlabsos-control-h-lg);
        padding-inline-start: var(--dlabsos-space-4);
        font-size: var(--dlabsos-fs-lg);
    }
    :global(.dlabsos-combobox-trigger) {
        position: absolute;
        right: 0.15rem;
        display: inline-flex;
        align-items: center;
        justify-content: center;
        width: 1.6rem;
        height: 1.6rem;
        border: none;
        background: transparent;
        color: var(--dlabsos-text-muted);
        cursor: pointer;
    }
    :global(.dlabsos-combobox-content) { max-height: 16rem; overflow-y: auto; min-width: var(--bits-combobox-anchor-width, 12rem); }
    }
</style>
