<!--
  ListBox — daftar pilihan berindeks aktif (pola ↑/↓/Enter) untuk hasil pencarian,
  notifikasi, dsb. `items` (datar) atau `groups` [{ key, label, total?, truncated?, items }];
  `activeIndex` datar lintas grup, tanpa wrap-around. `keyTarget` (mis. <input>) menerima
  ↑/↓/Enter sementara fokus tetap di sana (aria-activedescendant); tanpa itu ListBox
  sendiri fokusable. Hover mengubah activeIndex; Esc tidak ditangkap. Emit `activate`
  { item, index } dari klik/Enter. Slot `item` (let:item let:active let:index let:id —
  teruskan `id` ke <ListItem>), `groupHeader` (let:group), `empty`. Bagian dari @dlabsos/ui.
-->
<script>
    import { createEventDispatcher, onDestroy, setContext, tick } from 'svelte';
    import ListItem, { LISTBOX_CONTEXT } from './ListItem.svelte';
    import { t } from '../../../lib/i18n/index.js';

    export let items = [];
    export let groups = null;
    export let activeIndex = 0;
    export let getId = (item) => item?.id;
    export let keyTarget = null;
    export let label = '';

    const dispatch = createEventDispatcher();
    const uid = `dlabsos-listbox-${Math.random().toString(36).slice(2, 8)}`;
    setContext(LISTBOX_CONTEXT, true);

    let root;
    let boundTarget = null;
    let pointerDriven = false;

    $: sections = buildSections(groups, items, getId);
    $: flat = sections.flatMap((section) => section.entries);
    $: ownsFocus = !keyTarget;
    $: activeId = activeIndex >= 0 && activeIndex < flat.length ? optionId(activeIndex) : null;

    $: if (flat.length === 0) {
        if (activeIndex !== -1) activeIndex = -1;
    } else if (activeIndex >= flat.length) {
        activeIndex = flat.length - 1;
    } else if (activeIndex < 0) {
        activeIndex = 0;
    }

    $: bindTarget(keyTarget);
    $: syncTargetAttrs(boundTarget, activeId);
    $: if (root && activeIndex >= 0) reveal(activeIndex);

    function optionId(index) {
        return `${uid}-opt-${index}`;
    }

    function buildSections(groupList, itemList, idOf) {
        const source = Array.isArray(groupList) ? groupList : [{ key: '', items: itemList ?? [], plain: true }];
        let offset = 0;

        return source
            .filter((group) => (group.items ?? []).length > 0)
            .map((group, gi) => {
                const entries = group.items.map((item, i) => ({
                    item,
                    index: offset + i,
                    key: `${group.key ?? gi}:${idOf(item) ?? i}`,
                    disabled: !!item?.disabled,
                }));
                offset += entries.length;
                return { group, key: group.key ?? gi, entries, plain: !!group.plain };
            });
    }

    function step(direction, from = activeIndex) {
        let i = from + direction;
        while (i >= 0 && i < flat.length && flat[i].disabled) i += direction;
        if (i >= 0 && i < flat.length) activeIndex = i;
    }

    function activate(index) {
        const entry = flat[index];
        if (!entry || entry.disabled) return;
        dispatch('activate', { item: entry.item, index });
    }

    function onKey(event) {
        if (event.isComposing || event.altKey || event.ctrlKey || event.metaKey) return;

        if (event.key === 'ArrowDown') {
            event.preventDefault();
            step(1);
        } else if (event.key === 'ArrowUp') {
            event.preventDefault();
            step(-1);
        } else if (event.key === 'Enter') {
            if (activeIndex < 0 || !flat[activeIndex] || flat[activeIndex].disabled) return;
            event.preventDefault();
            activate(activeIndex);
        } else if (event.currentTarget === root && event.key === 'Home') {
            event.preventDefault();
            step(1, -1);
        } else if (event.currentTarget === root && event.key === 'End') {
            event.preventDefault();
            step(-1, flat.length);
        }
    }

    function hover(index) {
        if (index === activeIndex || flat[index]?.disabled) return;
        pointerDriven = true;
        activeIndex = index;
    }

    async function reveal(index) {
        if (pointerDriven) {
            pointerDriven = false;
            return;
        }
        await tick();
        root?.querySelector(`[data-index="${index}"]`)?.scrollIntoView({ block: 'nearest' });
    }

    function bindTarget(el) {
        if (el === boundTarget) return;
        unbindTarget();
        boundTarget = el || null;
        boundTarget?.addEventListener('keydown', onKey);
    }

    function unbindTarget() {
        if (!boundTarget) return;
        boundTarget.removeEventListener('keydown', onKey);
        boundTarget.removeAttribute('aria-activedescendant');
        boundTarget.removeAttribute('aria-controls');
        boundTarget = null;
    }

    function syncTargetAttrs(el, id) {
        if (!el) return;
        el.setAttribute('aria-controls', uid);
        if (id) el.setAttribute('aria-activedescendant', id);
        else el.removeAttribute('aria-activedescendant');
    }

    onDestroy(unbindTarget);
</script>

<!-- svelte-ignore a11y-no-noninteractive-tabindex -->
<div
    bind:this={root}
    id={uid}
    class="dlabsos-listbox"
    role="listbox"
    aria-label={label || undefined}
    aria-activedescendant={ownsFocus ? activeId || undefined : undefined}
    tabindex={ownsFocus ? 0 : undefined}
    on:keydown={ownsFocus ? onKey : undefined}
>
    {#each sections as section (section.key)}
        <div
            class="dlabsos-listbox-group"
            role={section.plain ? 'presentation' : 'group'}
            aria-labelledby={section.plain ? undefined : `${uid}-grp-${section.key}`}
        >
            {#if !section.plain}
                <div class="dlabsos-listbox-group-header" id="{uid}-grp-{section.key}">
                    <slot name="groupHeader" group={section.group}>
                        <span class="dlabsos-listbox-group-label">
                            {section.group.label ?? ''}{#if section.group.total != null} ({section.group.total}){/if}
                        </span>
                        {#if section.group.truncated}
                            <span class="dlabsos-listbox-group-note">{$t('listbox.truncated', { count: section.group.items.length })}</span>
                        {/if}
                    </slot>
                </div>
            {/if}
            {#each section.entries as entry (entry.key)}
                <div
                    class="dlabsos-listbox-cell"
                    role="presentation"
                    data-index={entry.index}
                    on:click={() => activate(entry.index)}
                    on:mousemove={() => hover(entry.index)}
                >
                    <slot item={entry.item} index={entry.index} active={entry.index === activeIndex} id={optionId(entry.index)} name="item">
                        <ListItem
                            id={optionId(entry.index)}
                            title={entry.item?.title ?? entry.item?.label ?? ''}
                            description={entry.item?.description ?? ''}
                            disabled={entry.disabled}
                            active={entry.index === activeIndex}
                        />
                    </slot>
                </div>
            {/each}
        </div>
    {/each}
    {#if flat.length === 0}
        <slot name="empty"><div class="dlabsos-listbox-empty">{$t('listbox.empty')}</div></slot>
    {/if}
</div>

<style>
    @layer dlabsos.components {
        .dlabsos-listbox {
            display: flex;
            flex-direction: column;
            gap: var(--dlabsos-space-1);
            outline: none;
        }

        .dlabsos-listbox:focus-visible {
            outline: 2px solid var(--dlabsos-blue);
            outline-offset: 1px;
            border-radius: var(--dlabsos-radius-sm);
        }

        .dlabsos-listbox-group-header {
            display: flex;
            align-items: baseline;
            gap: var(--dlabsos-space-2);
            padding: var(--dlabsos-space-2) var(--dlabsos-space-3) var(--dlabsos-space-1);
            color: var(--dlabsos-text-dim);
            font-size: var(--dlabsos-fs-xs);
            font-weight: 600;
            text-transform: uppercase;
            letter-spacing: 0.04em;
        }

        .dlabsos-listbox-group-note {
            font-weight: 400;
            text-transform: none;
            letter-spacing: 0;
        }

        .dlabsos-listbox-empty {
            padding: var(--dlabsos-space-3);
            color: var(--dlabsos-text-dim);
            font-size: var(--dlabsos-fs-md);
            text-align: center;
        }
    }
</style>
