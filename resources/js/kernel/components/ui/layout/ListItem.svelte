<!--
  ListItem — satu baris daftar interaktif: ikon + judul/deskripsi + meta/aksi.
  Di dalam <ListBox> berperan `option` (fokus dipegang ListBox); berdiri sendiri
  berperan `button` (Enter/Space memicu `click`). `highlight` menyorot kueri di
  title & description lewat <mark>. Slot default menggantikan blok title/description;
  `trailing` = konten kanan (Tag, tanggal); `actions` = tombol yang muncul saat
  hover/fokus menggantikan meta+trailing, dan kliknya tidak memicu `click` item.
  `icon` boleh komponen atau string key. `truncate` membuat title & description
  masing-masing satu baris berelipsis (tinggi baris tetap; default mati). `tone="neutral"` = pilihan abu
  membulat tanpa garis biru (daftar ala Notes di <ListSection>); `caption` = teks tegas di depan description
  (tanggal); slot `footer` = baris meta ketiga (folder). Bagian dari @dlabsos/ui.
-->
<script context="module">
    export const LISTBOX_CONTEXT = 'dlabsos:listbox';
</script>

<script>
    import { createEventDispatcher, getContext } from 'svelte';
    import { resolveIcon } from '../../icons.js';
    import { splitHighlight } from '../../../lib/highlight.js';

    export let title = '';
    export let description = '';
    export let meta = '';
    export let icon = null;
    export let selected = false;
    export let active = false;
    export let unread = false;
    export let disabled = false;
    export let truncate = false;
    export let highlight = '';
    export let id = undefined;
    export let tone = 'accent';
    export let caption = '';

    const dispatch = createEventDispatcher();
    const inListBox = getContext(LISTBOX_CONTEXT) === true;

    $: IconCmp = typeof icon === 'string' ? resolveIcon(icon) : icon;
    $: titleParts = splitHighlight(title, highlight);
    $: descriptionParts = splitHighlight(description, highlight);

    function onClick(event) {
        if (!disabled) dispatch('click', event);
    }

    function onKeydown(event) {
        if (inListBox || disabled || event.target !== event.currentTarget) return;
        if (event.key !== 'Enter' && event.key !== ' ') return;
        event.preventDefault();
        dispatch('click', event);
    }
</script>

<!-- svelte-ignore a11y-no-noninteractive-tabindex -->
<div
    {id}
    class="dlabsos-listitem"
    class:is-selected={selected}
    class:is-active={active}
    class:is-unread={unread}
    class:is-disabled={disabled}
    class:is-truncate={truncate}
    class:is-neutral={tone === 'neutral'}
    role={inListBox ? 'option' : 'button'}
    tabindex={inListBox || disabled ? -1 : 0}
    aria-selected={inListBox ? selected || active : undefined}
    aria-disabled={disabled || undefined}
    on:click={onClick}
    on:keydown={onKeydown}
>
    {#if IconCmp}
        <span class="dlabsos-listitem-icon"><svelte:component this={IconCmp} size={16} strokeWidth={1.7} /></span>
    {/if}
    <div class="dlabsos-listitem-main">
        <slot>
            {#if title !== ''}
                <div class="dlabsos-listitem-title">
                    {#each titleParts as part}{#if part.match}<mark>{part.text}</mark>{:else}{part.text}{/if}{/each}
                </div>
            {/if}
            {#if description !== '' || caption !== ''}
                <div class="dlabsos-listitem-desc">
                    {#if caption !== ''}<span class="dlabsos-listitem-caption">{caption}</span>{/if}
                    {#each descriptionParts as part}{#if part.match}<mark>{part.text}</mark>{:else}{part.text}{/if}{/each}
                </div>
            {/if}
        </slot>
        {#if $$slots.footer}<div class="dlabsos-listitem-footer"><slot name="footer" /></div>{/if}
    </div>
    {#if meta !== '' || $$slots.trailing || $$slots.actions}
        <div class="dlabsos-listitem-end">
            {#if meta !== '' || $$slots.trailing}
                <div class="dlabsos-listitem-trailing">
                    {#if meta !== ''}<span class="dlabsos-listitem-meta">{meta}</span>{/if}
                    <slot name="trailing" />
                </div>
            {/if}
            {#if $$slots.actions}
                <div class="dlabsos-listitem-actions" role="presentation" on:click|stopPropagation on:keydown|stopPropagation>
                    <slot name="actions" />
                </div>
            {/if}
        </div>
    {/if}
</div>

<style>
    @layer dlabsos.components {
        .dlabsos-listitem {
            display: flex;
            align-items: center;
            gap: var(--dlabsos-space-2);
            padding: var(--dlabsos-space-2) var(--dlabsos-space-3);
            border-radius: var(--dlabsos-radius-sm);
            color: var(--dlabsos-text);
            font-size: var(--dlabsos-fs-md);
            text-align: left;
            cursor: pointer;
            user-select: none;
            min-width: 0;
        }

        .dlabsos-listitem:hover,
        .dlabsos-listitem.is-active {
            background: var(--dlabsos-hover-bg);
        }

        .dlabsos-listitem.is-selected {
            background: var(--dlabsos-surface-hover);
            box-shadow: inset 2px 0 0 var(--dlabsos-blue);
        }

        .dlabsos-listitem.is-neutral {
            border-radius: var(--dlabsos-radius-lg);
        }

        .dlabsos-listitem.is-neutral:hover,
        .dlabsos-listitem.is-neutral.is-active {
            background: var(--dlabsos-fill-secondary);
        }

        .dlabsos-listitem.is-neutral.is-selected {
            background: var(--dlabsos-fill-secondary-hover);
            box-shadow: none;
        }

        .dlabsos-listitem:focus-visible {
            outline: 2px solid var(--dlabsos-blue);
            outline-offset: -2px;
        }

        .dlabsos-listitem.is-disabled {
            opacity: 0.5;
            cursor: default;
        }

        .dlabsos-listitem-icon {
            display: flex;
            flex-shrink: 0;
            color: var(--dlabsos-blue);
        }

        .dlabsos-listitem-main {
            flex: 1;
            min-width: 0;
        }

        .dlabsos-listitem-title {
            font-weight: 500;
            overflow-wrap: anywhere;
        }

        .dlabsos-listitem.is-unread .dlabsos-listitem-title {
            font-weight: 700;
        }

        .dlabsos-listitem-desc {
            margin-top: 0.1rem;
            color: var(--dlabsos-text-muted);
            font-size: var(--dlabsos-fs-sm);
            overflow-wrap: anywhere;
        }

        .dlabsos-listitem-caption {
            margin-right: var(--dlabsos-space-2);
            color: var(--dlabsos-text);
        }

        .dlabsos-listitem-footer {
            display: flex;
            align-items: center;
            gap: var(--dlabsos-space-1);
            margin-top: 0.15rem;
            color: var(--dlabsos-text-muted);
            font-size: var(--dlabsos-fs-sm);
        }

        .dlabsos-listitem.is-truncate .dlabsos-listitem-title,
        .dlabsos-listitem.is-truncate .dlabsos-listitem-desc {
            white-space: nowrap;
            overflow: hidden;
            text-overflow: ellipsis;
            overflow-wrap: normal;
        }

        .dlabsos-listitem mark {
            background: rgb(var(--dlabsos-warn-rgb) / 0.35);
            color: inherit;
            border-radius: 2px;
        }

        .dlabsos-listitem-end {
            display: grid;
            flex-shrink: 0;
            align-items: center;
            justify-items: end;
        }

        .dlabsos-listitem-trailing,
        .dlabsos-listitem-actions {
            grid-area: 1 / 1;
            display: flex;
            align-items: center;
            gap: var(--dlabsos-space-2);
        }

        .dlabsos-listitem-meta {
            color: var(--dlabsos-text-dim);
            font-size: var(--dlabsos-fs-sm);
            white-space: nowrap;
        }

        .dlabsos-listitem-actions {
            opacity: 0;
            pointer-events: none;
        }

        .dlabsos-listitem-actions :global(.dlabsos-btn) {
            min-height: 0;
            height: var(--dlabsos-affordance-size);
        }

        .dlabsos-listitem-actions :global(.dlabsos-btn.icon-only) {
            width: var(--dlabsos-affordance-size);
            padding: 0;
        }

        .dlabsos-listitem:hover .dlabsos-listitem-actions,
        .dlabsos-listitem:focus-within .dlabsos-listitem-actions {
            opacity: 1;
            pointer-events: auto;
        }

        .dlabsos-listitem:hover .dlabsos-listitem-end > :not(:last-child),
        .dlabsos-listitem:focus-within .dlabsos-listitem-end > :not(:last-child) {
            visibility: hidden;
        }
    }
</style>
