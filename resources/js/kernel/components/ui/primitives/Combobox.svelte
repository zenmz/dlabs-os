<!-- Combobox: themed Select with an optional search box (bits-ui Popover + Command). options = string[] | {value,label}[]; bind:value keeps the option's own value type; emits change with the value in `detail`. `searchable={false}` for short lists. @dlabsos/ui. -->
<script>
    import { Popover, Command } from 'bits-ui';
    import { createEventDispatcher, tick } from 'svelte';
    import ChevronDown from '@lucide/svelte/icons/chevron-down';
    import Check from '@lucide/svelte/icons/check';
    import { t } from '../../../lib/i18n/index.js';

    export let options = [];
    export let value = '';
    export let placeholder = null;
    export let size = 'md'; // 'sm' | 'md' | 'lg'
    export let disabled = false;
    export let invalid = false;
    export let searchable = true;
    export let searchPlaceholder = null;
    export let id = undefined;

    const dispatch = createEventDispatcher();
    let open = false;
    let highlighted = '';
    let rootEl = null;

    // `key` is the string the list works with (prefixed: bits-ui falls back to the item text for an empty value); `raw` goes back out so a numeric id stays a number, as with a bound <select>.
    const keyOf = (v) => `v:${v ?? ''}`;
    $: normalized = options.map((o) =>
        typeof o === 'object' && o !== null
            ? { key: keyOf(o.value), raw: o.value, label: String(o.label ?? o.value) }
            : { key: keyOf(o), raw: o, label: String(o) }
    );
    $: currentKey = keyOf(value);
    $: selected = normalized.find((o) => o.key === currentKey);

    // Filter on the label, not the value: values are often ids that mean nothing to the person typing.
    const byLabel = (_value, search, keywords = []) => (keywords.join(' ').toLowerCase().includes(search.toLowerCase()) ? 1 : 0);

    async function onOpenChange(next) {
        open = next;
        if (!next) return;
        highlighted = selected?.key ?? normalized[0]?.key ?? '';
        if (!searchable) {
            await tick();
            rootEl?.focus();
        }
    }

    // The list is portaled outside any dialog panel, so a dialog would take this Escape as its own and close.
    function onListKeydown(event) {
        if (event.key !== 'Escape') return;
        event.preventDefault();
        event.stopPropagation();
        open = false;
    }

    function choose(option) {
        open = false;
        if (option.key === currentKey) return;
        value = option.raw;
        dispatch('change', option.raw);
    }
</script>

<Popover.Root {open} onOpenChange={onOpenChange}>
    <Popover.Trigger
        {id}
        {disabled}
        class="dlabsos-combobox-trigger {size === 'sm' ? 'sm' : size === 'lg' ? 'lg' : ''} {invalid ? 'is-invalid' : ''}"
        aria-invalid={invalid || undefined}
        {...$$restProps}
    >
        <span class="dlabsos-combobox-label" class:is-placeholder={!selected}>{selected?.label ?? placeholder ?? $t('ui.combobox.choose')}</span>
        <ChevronDown size={size === 'sm' ? 12 : 14} strokeWidth={2} />
    </Popover.Trigger>
    <Popover.Portal>
        <Popover.Content class="dlabsos-menu dlabsos-combobox-content" align="start" sideOffset={4}>
            <Command.Root bind:value={highlighted} filter={byLabel} loop bind:ref={rootEl} class="dlabsos-combobox-command" tabindex={searchable ? undefined : -1} onkeydown={onListKeydown}>
                {#if searchable}
                    <Command.Input class="dlabsos-combobox-search" placeholder={searchPlaceholder ?? $t('ui.combobox.placeholder')} aria-label={searchPlaceholder ?? $t('ui.combobox.placeholder')} />
                {/if}
                <Command.List class="dlabsos-combobox-list">
                    <Command.Empty class="dlabsos-empty">{$t('ui.combobox.empty')}</Command.Empty>
                    {#each normalized as option (option.key)}
                        <Command.Item class="dlabsos-menu-item dlabsos-combobox-item" value={option.key} keywords={[option.label]} onSelect={() => choose(option)}>
                            <span class="dlabsos-combobox-check">{#if option.key === currentKey}<Check size={14} strokeWidth={2.2} />{/if}</span>
                            <span>{option.label}</span>
                        </Command.Item>
                    {/each}
                </Command.List>
            </Command.Root>
        </Popover.Content>
    </Popover.Portal>
</Popover.Root>

<style>
    @layer dlabsos.components {
    /* Trigger and content render through bits-ui (content via Portal), not this template: :global so they are not pruned. */
    :global(.dlabsos-combobox-trigger) {
        display: inline-flex;
        align-items: center;
        justify-content: space-between;
        gap: var(--dlabsos-space-2);
        box-sizing: border-box;
        min-width: 8rem;
        max-width: 100%;
        height: var(--dlabsos-control-h-md);
        padding: 0 var(--dlabsos-space-3);
        background: var(--dlabsos-glass-bg);
        -webkit-backdrop-filter: var(--dlabsos-glass-filter);
        backdrop-filter: var(--dlabsos-glass-filter);
        border: 1px solid var(--dlabsos-glass-border);
        border-radius: var(--dlabsos-radius-full);
        box-shadow: var(--dlabsos-glass-shadow);
        color: var(--dlabsos-text);
        font: inherit;
        font-size: var(--dlabsos-fs-body);
        text-align: left;
        cursor: pointer;
        transition: background-color 0.15s ease, border-color 0.15s ease, box-shadow 0.15s ease;
    }
    :global(.dlabsos-combobox-trigger:focus-visible),
    :global(.dlabsos-combobox-trigger[data-state='open']) {
        outline: none;
        background: var(--dlabsos-glass-bg-focus);
        border-color: var(--dlabsos-blue);
    }
    :global(.dlabsos-combobox-trigger:disabled) { opacity: 0.5; cursor: not-allowed; }
    :global(.dlabsos-combobox-trigger.is-invalid) { border-color: var(--dlabsos-danger); }
    :global(.dlabsos-combobox-trigger.sm) { height: var(--dlabsos-control-h-sm); padding: 0 var(--dlabsos-space-2); font-size: var(--dlabsos-fs-sm); }
    :global(.dlabsos-combobox-trigger.lg) { height: var(--dlabsos-control-h-lg); padding: 0 var(--dlabsos-space-4); font-size: var(--dlabsos-fs-lg); }
    :global(.dlabsos-combobox-trigger > svg) { flex-shrink: 0; color: var(--dlabsos-text-muted); }
    :global(.dlabsos-combobox-label) { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
    :global(.dlabsos-combobox-label.is-placeholder) { color: var(--dlabsos-text-muted); }

    :global(.dlabsos-combobox-content) { min-width: var(--bits-popover-anchor-width, 12rem); max-width: 24rem; padding: var(--dlabsos-space-1); }
    :global(.dlabsos-combobox-command) { display: flex; flex-direction: column; gap: var(--dlabsos-space-1); outline: none; }
    :global(.dlabsos-combobox-search) { width: 100%; height: var(--dlabsos-control-h-sm); font-size: var(--dlabsos-fs-sm); }
    :global(.dlabsos-combobox-list) { max-height: 16rem; overflow-y: auto; }
    :global(.dlabsos-combobox-item) { display: flex; align-items: center; gap: var(--dlabsos-space-2); cursor: pointer; }
    :global(.dlabsos-combobox-item[data-selected]) { background: var(--dlabsos-surface-hover); }
    :global(.dlabsos-combobox-check) { display: inline-flex; width: 14px; flex-shrink: 0; color: var(--dlabsos-blue); }
    }
</style>
