<!--
  Tabs — bar tab horizontal. Membungkus atom .dlabsos-tabs/.dlabsos-tab (app.css).
  `tabs` = array string ATAU { value, label, icon?, badge?, closable?, dirty?, iconColor?, title?, closeLabel? }.
  `bind:active` menyimpan value tab terpilih. `variant`: 'underline' (default) | 'pills' | 'document'.
  `size`: null | 'sm'. Panel konten diurus konsumen (mis. {#if active === 'x'}). @dlabsos/ui.

  document: tab datar ala editor (garis biru inset di atas saat aktif, dipisah border-right), strip scroll horizontal, lebar maks 200px.
  - Tutup: event `close` (detail = value). Komponen TIDAK menghapus tab; konsumen yang mengubah `tabs`,
    jadi veto async (konfirmasi dirty/shutdown) tetap di tangan konsumen. Klik tengah ikut menutup
    (`closeOnMiddleClick`), begitu juga Delete saat tab terfokus. `dirty` tampil sebagai titik yang
    berubah jadi × saat hover.
  - Reorder: `reorderable` + event `reorder` ({ order, from, to }), dikirim sekali saat pointerup.
    Selama drag urutan draft dipakai visual; konsumen harus langsung memperbarui `tabs` sesuai `order`.
  - Event `contextmenu` ({ value, event }); menu-nya diurus konsumen.
  - Slot: `tabActions` (let:tab, di dalam tab), `end` (di ujung strip, ikut scroll), `trailing` (di luar strip).

  Keyboard: tab hanya dipindah FOKUS-nya dengan ←/→/Home/End (melingkar); aktivasi tetap lewat
  Enter/Space atau klik, bukan otomatis. Alasannya, aktivasi biasanya memuat panel berat atau
  memicu efek samping konsumen. Roving tabindex hanya di variant document; varian lain tetap
  memasukkan tiap tab ke urutan Tab seperti sebelumnya.
-->
<script>
    import { createEventDispatcher, onDestroy, tick } from 'svelte';
    import { flip } from 'svelte/animate';
    import { resolveIcon } from '../../icons.js';
    import { t as tr } from '../../../lib/i18n/index.js';
    import { insertIndex, moveItem, passedThreshold } from '../../../lib/tabReorder.js';

    export let tabs = [];
    export let active = undefined;
    export let variant = 'underline'; // underline | pills | document
    export let size = null; // null | 'sm'
    export let reorderable = false;
    export let closeOnMiddleClick = true;

    let klass = '';
    export { klass as class };

    const dispatch = createEventDispatcher();
    const XIcon = resolveIcon('x');

    let stripEl;
    let focused = null;
    let draft = null;
    let dragValue;
    let dragDx = 0;
    let stopDrag = null;

    $: normalized = tabs.map((t) => {
        if (typeof t === 'object' && t !== null) {
            const rawIcon = t.icon;
            const iconCmp = typeof rawIcon === 'string' ? resolveIcon(rawIcon) : rawIcon;
            return {
                value: t.value,
                label: t.label ?? t.value,
                icon: iconCmp,
                badge: t.badge ?? null,
                closable: !!t.closable,
                dirty: !!t.dirty,
                iconColor: t.iconColor ?? null,
                title: t.title ?? null,
                closeLabel: t.closeLabel ?? null,
            };
        }
        return { value: t, label: String(t), icon: null, badge: null, closable: false, dirty: false, iconColor: null, title: null, closeLabel: null };
    });

    $: if (active === undefined && normalized.length) active = normalized[0].value;

    $: byValue = new Map(normalized.map((t) => [t.value, t]));
    $: shown = draft ? draft.map((v) => byValue.get(v)).filter(Boolean) : normalized;
    $: isDocument = variant === 'document';
    $: hasClosable = isDocument && normalized.some((t) => t.closable);
    $: stop = byValue.has(focused) ? focused : byValue.has(active) ? active : normalized[0]?.value;

    $: if (isDocument && stripEl && active !== undefined) revealActive(active);

    async function revealActive() {
        await tick();
        stripEl?.querySelector(':scope > [aria-selected="true"]')?.scrollIntoView?.({ block: 'nearest', inline: 'nearest' });
    }

    function select(val) {
        if (active !== val) {
            active = val;
            dispatch('change', val);
        }
    }

    function tabEls() {
        return Array.from(stripEl.querySelectorAll(':scope > [role="tab"]'));
    }

    function onKeydown(e, tab) {
        if (e.target !== e.currentTarget) return;
        const i = shown.indexOf(tab);
        const last = shown.length - 1;
        let to = -1;
        if (e.key === 'ArrowRight') to = i >= last ? 0 : i + 1;
        else if (e.key === 'ArrowLeft') to = i <= 0 ? last : i - 1;
        else if (e.key === 'Home') to = 0;
        else if (e.key === 'End') to = last;
        else if (e.key === 'Delete' && tab.closable) {
            e.preventDefault();
            dispatch('close', tab.value);
            return;
        } else if ((e.key === 'Enter' || e.key === ' ') && e.currentTarget.tagName !== 'BUTTON') {
            e.preventDefault();
            select(tab.value);
            return;
        } else return;
        e.preventDefault();
        tabEls()[to]?.focus();
    }

    function onMouseDown(e, tab) {
        if (e.button === 1 && closeOnMiddleClick && tab.closable) {
            e.preventDefault();
            dispatch('close', tab.value);
        }
    }

    function onFocusOut(e) {
        if (!stripEl.contains(e.relatedTarget)) focused = null;
    }

    function onPointerDown(e, value) {
        if (!reorderable || e.button !== 0 || draft || normalized.length < 2) return;
        if (e.target.closest('[data-tab-action]')) return;

        const startX = e.clientX;
        const origin = normalized.map((t) => t.value);
        let started = false;
        let lastX = startX;
        let placedX = null;
        let grabOffset = 0;
        let raf = 0;

        function follow(clientX) {
            const el = tabEls()[draft.indexOf(value)];
            if (!el) return;
            const natural = el.getBoundingClientRect().left - dragDx;
            dragDx = clientX - grabOffset - natural;
        }

        async function place(clientX) {
            placedX = clientX;
            const from = draft.indexOf(value);
            const mids = tabEls()
                .filter((_, i) => i !== from)
                .map((el) => {
                    const r = el.getBoundingClientRect();
                    return r.left + r.width / 2;
                });
            const to = insertIndex(mids, clientX);
            if (to !== from) draft = moveItem(draft, from, to);
            await tick();
            follow(clientX);
        }

        function schedule() {
            if (raf) return;
            raf = requestAnimationFrame(async () => {
                await place(lastX);
                raf = 0;
                if (draft && lastX !== placedX) schedule();
            });
        }

        function onMove(ev) {
            lastX = ev.clientX;
            if (!started) {
                if (!passedThreshold(startX, lastX)) return;
                started = true;
                const el = tabEls()[origin.indexOf(value)];
                grabOffset = startX - el.getBoundingClientRect().left;
                dragValue = value;
                dragDx = 0;
                draft = origin.slice();
            }
            schedule();
        }

        function swallowClick(ev) {
            ev.preventDefault();
            ev.stopPropagation();
        }

        function cleanup() {
            window.removeEventListener('pointermove', onMove);
            window.removeEventListener('pointerup', onEnd);
            window.removeEventListener('pointercancel', onEnd);
            cancelAnimationFrame(raf);
            stopDrag = null;
        }

        async function onEnd() {
            cleanup();
            if (!started) return;
            await place(lastX);
            const order = draft;
            draft = null;
            dragValue = undefined;
            dragDx = 0;
            const from = origin.indexOf(value);
            const to = order.indexOf(value);
            if (from !== to) dispatch('reorder', { order, from, to });

            window.addEventListener('click', swallowClick, { capture: true, once: true });
            setTimeout(() => window.removeEventListener('click', swallowClick, { capture: true }), 300);
        }

        window.addEventListener('pointermove', onMove);
        window.addEventListener('pointerup', onEnd);
        window.addEventListener('pointercancel', onEnd);
        stopDrag = cleanup;
    }

    onDestroy(() => stopDrag?.());
</script>

<div
    class="dlabsos-tabs {klass}"
    class:variant-pills={variant === 'pills'}
    class:variant-document={isDocument}
    class:size-sm={size === 'sm'}
>
    <div
        class="dlabsos-tabs-strip"
        class:is-reordering={draft !== null}
        role="tablist"
        bind:this={stripEl}
        on:focusout={onFocusOut}
    >
        {#each shown as t (t.value)}
            {@const nested = t.closable || t.dirty || $$slots.tabActions}
            <svelte:element
                this={nested ? 'div' : 'button'}
                class="dlabsos-tab"
                class:is-active={active === t.value}
                class:is-dirty={t.dirty}
                class:is-dragging={dragValue === t.value}
                role="tab"
                aria-selected={active === t.value}
                tabindex={isDocument ? (stop === t.value ? 0 : -1) : nested ? 0 : undefined}
                type={nested ? undefined : 'button'}
                title={t.title ?? undefined}
                style:transform={dragValue === t.value ? `translateX(${dragDx}px)` : null}
                animate:flip={{ duration: dragValue === t.value ? 0 : 150 }}
                on:click={() => select(t.value)}
                on:focus={() => (focused = t.value)}
                on:keydown={(e) => onKeydown(e, t)}
                on:mousedown={(e) => onMouseDown(e, t)}
                on:pointerdown={(e) => onPointerDown(e, t.value)}
                on:contextmenu={(e) => dispatch('contextmenu', { value: t.value, event: e })}
            >
                {#if t.icon}
                    <span class="dlabsos-tab-icon" style:color={t.iconColor}>
                        <svelte:component this={t.icon} size={size === 'sm' ? 13 : 15} strokeWidth={1.8} />
                    </span>
                {/if}
                <span class="dlabsos-tab-label">{t.label}</span>
                {#if t.badge !== null && t.badge !== undefined && t.badge !== ''}
                    <span class="dlabsos-tab-badge">{t.badge}</span>
                {/if}
                {#if $$slots.tabActions}
                    <span class="dlabsos-tab-actions" data-tab-action>
                        <slot name="tabActions" tab={t} />
                    </span>
                {/if}
                {#if t.closable}
                    <button
                        type="button"
                        class="dlabsos-tab-close"
                        data-tab-action
                        tabindex="-1"
                        aria-label={t.closeLabel ?? $tr('tabs.close', { label: t.label })}
                        title={t.closeLabel ?? undefined}
                        on:click|stopPropagation={() => dispatch('close', t.value)}
                    >
                        {#if t.dirty}<span class="dlabsos-tab-dot"></span>{/if}
                        <span class="dlabsos-tab-x"><svelte:component this={XIcon} size={12} strokeWidth={2} /></span>
                    </button>
                {:else if t.dirty}
                    <span class="dlabsos-tab-close is-static" aria-hidden="true"><span class="dlabsos-tab-dot"></span></span>
                {:else if hasClosable}
                    <span class="dlabsos-tab-close is-static" aria-hidden="true"></span>
                {/if}
            </svelte:element>
        {/each}
        {#if $$slots.end}<span class="dlabsos-tabs-end"><slot name="end" /></span>{/if}
    </div>
    {#if $$slots.trailing}<span class="dlabsos-tabs-trailing"><slot name="trailing" /></span>{/if}
</div>

<style>
    @layer dlabsos.components {
        /* Tabs — bar tab horizontal */
        .dlabsos-tabs {
            display: flex;
            align-items: center;
            gap: var(--dlabsos-space-1);
            border-bottom: 1px solid var(--dlabsos-divider);
        }

        .dlabsos-tabs-strip {
            display: flex;
            align-items: center;
            gap: var(--dlabsos-space-1);
        }

        .dlabsos-tab {
            display: inline-flex;
            align-items: center;
            gap: 0.35rem;
            padding: var(--dlabsos-space-2) var(--dlabsos-space-3);
            border: none;
            background: transparent;
            color: var(--dlabsos-text-muted);
            cursor: pointer;
            font-size: var(--dlabsos-fs-md);
            font-family: inherit;
            border-bottom: 2px solid transparent;
            margin-bottom: -1px;
            white-space: nowrap;
            transition: color 0.15s ease, background-color 0.15s ease, border-color 0.15s ease;
        }

        .dlabsos-tab:hover {
            color: var(--dlabsos-text);
        }

        .dlabsos-tab.is-active {
            color: var(--dlabsos-blue);
            border-bottom-color: var(--dlabsos-blue);
        }

        .dlabsos-tab-icon {
            display: inline-flex;
            align-items: center;
            justify-content: center;
            flex-shrink: 0;
        }

        .dlabsos-tab-badge {
            display: inline-flex;
            align-items: center;
            justify-content: center;
            font-size: var(--dlabsos-fs-xs);
            font-weight: var(--dlabsos-fw-semibold);
            padding: 0.1rem 0.35rem;
            border-radius: var(--dlabsos-radius-full);
            background: var(--dlabsos-panel-bg-muted);
            color: var(--dlabsos-text-muted);
            border: 1px solid var(--dlabsos-panel-border);
            line-height: 1;
        }

        .dlabsos-tab.is-active .dlabsos-tab-badge {
            background: rgb(var(--dlabsos-blue-rgb) / 0.12);
            color: var(--dlabsos-blue);
            border-color: rgb(var(--dlabsos-blue-rgb) / 0.25);
        }

        /* Variant: Pills (misal navigasi toolbar / sub-header) */
        .variant-pills {
            border-bottom: none;
            gap: 0.25rem;
        }

        .variant-pills .dlabsos-tabs-strip {
            gap: 0.25rem;
        }

        .variant-pills .dlabsos-tab {
            border-bottom: none;
            margin-bottom: 0;
            border-radius: var(--dlabsos-radius-md);
            border: 1px solid transparent;
        }

        .variant-pills .dlabsos-tab:hover {
            background: var(--dlabsos-hover-bg);
            color: var(--dlabsos-text);
        }

        .variant-pills .dlabsos-tab.is-active {
            background: rgb(var(--dlabsos-blue-rgb) / 0.1);
            color: var(--dlabsos-blue);
            border-color: rgb(var(--dlabsos-blue-rgb) / 0.2);
            font-weight: 600;
        }

        /* Variant: Document (strip tab ala editor; bisa ditutup, di-drag, di-scroll) */
        .variant-document {
            align-items: stretch;
        }

        .variant-document .dlabsos-tabs-strip {
            flex: 1 1 auto;
            min-width: 0;
            align-items: stretch;
            gap: 0;
            overflow-x: auto;
            scrollbar-width: thin;
        }

        .variant-document .dlabsos-tabs-strip.is-reordering {
            user-select: none;
            cursor: grabbing;
        }

        .variant-document .dlabsos-tab {
            flex: 0 0 auto;
            max-width: 200px;
            min-width: 0;
            margin-bottom: 0;
            border-bottom: none;
            border-right: 1px solid var(--dlabsos-panel-border);
            gap: var(--dlabsos-space-2);
            padding: 0 0 0 var(--dlabsos-space-3);
            font-size: var(--dlabsos-fs-xs);
            user-select: none;
        }

        .variant-document .dlabsos-tab:not(:has(.dlabsos-tab-close)) {
            padding-right: var(--dlabsos-space-3);
        }

        .variant-document .dlabsos-tab:hover {
            background: var(--dlabsos-surface-soft);
        }

        .variant-document .dlabsos-tab.is-active {
            background: var(--dlabsos-panel-bg);
            box-shadow: inset 0 2px 0 var(--dlabsos-blue);
            color: var(--dlabsos-text);
        }

        /* Padding vertikal hanya di label: × dan aksi di sebelahnya terpusat dan tak menambah tinggi tab. */
        .variant-document .dlabsos-tab-label {
            padding-block: var(--dlabsos-space-2);
            line-height: 1.25;
        }

        .dlabsos-tabs-end,
        .dlabsos-tabs-trailing {
            display: inline-flex;
            align-items: center;
            gap: var(--dlabsos-space-1);
            padding-inline: var(--dlabsos-space-1);
        }

        /* Tombol + dan cari di strip dokumen ikut ringkas; tombol md 32px membuat seluruh strip setinggi itu. */
        .variant-document .dlabsos-tabs-end :global(.dlabsos-btn),
        .variant-document .dlabsos-tabs-trailing :global(.dlabsos-btn) {
            min-height: 0;
            height: var(--dlabsos-affordance-size);
        }

        .variant-document .dlabsos-tabs-end :global(.dlabsos-btn.icon-only),
        .variant-document .dlabsos-tabs-trailing :global(.dlabsos-btn.icon-only) {
            width: var(--dlabsos-affordance-size);
            padding: 0;
        }

        .variant-document .dlabsos-tab-close {
            width: var(--dlabsos-affordance-size);
            height: var(--dlabsos-affordance-size);
            margin-right: var(--dlabsos-space-1);
        }

        .variant-document .dlabsos-tab-actions :global(.dlabsos-btn) {
            min-height: 0;
            height: var(--dlabsos-affordance-size);
        }

        .variant-document .dlabsos-tab-actions :global(.dlabsos-btn.icon-only) {
            width: var(--dlabsos-affordance-size);
            padding: 0;
        }

        .variant-document .dlabsos-tab:focus-visible {
            outline: 2px solid rgb(var(--dlabsos-blue-rgb) / 0.5);
            outline-offset: -2px;
        }

        .variant-document .dlabsos-tab.is-dragging {
            position: relative;
            z-index: 2;
            background: var(--dlabsos-panel-bg-muted);
            box-shadow: 0 2px 8px rgb(0 0 0 / 0.2);
            pointer-events: none;
        }

        .variant-document .dlabsos-tab-label {
            min-width: 0;
            overflow: hidden;
            text-overflow: ellipsis;
        }

        .dlabsos-tab-actions {
            display: inline-flex;
            align-items: center;
            flex-shrink: 0;
        }

        .dlabsos-tab-close {
            position: relative;
            display: inline-flex;
            align-items: center;
            justify-content: center;
            flex: 0 0 auto;
            width: 1.4rem;
            height: 1.4rem;
            padding: 0;
            border: none;
            border-radius: var(--dlabsos-radius-sm);
            background: transparent;
            color: inherit;
            cursor: pointer;
        }

        .dlabsos-tab-close.is-static {
            cursor: inherit;
        }

        button.dlabsos-tab-close:hover {
            background: rgb(var(--dlabsos-danger-rgb) / 0.12);
            color: var(--dlabsos-danger);
        }

        .dlabsos-tab-x {
            display: inline-flex;
            opacity: 0;
        }

        .dlabsos-tab:hover .dlabsos-tab-x,
        .dlabsos-tab.is-active .dlabsos-tab-x,
        .dlabsos-tab:focus-visible .dlabsos-tab-x,
        .dlabsos-tab-close:focus-visible .dlabsos-tab-x {
            opacity: 1;
        }

        .dlabsos-tab-dot {
            position: absolute;
            inset: 0;
            margin: auto;
            width: 0.5rem;
            height: 0.5rem;
            border-radius: var(--dlabsos-radius-full);
            background: currentColor;
        }

        .dlabsos-tab.is-dirty .dlabsos-tab-x {
            opacity: 0;
        }

        .dlabsos-tab.is-dirty:hover .dlabsos-tab-x,
        .dlabsos-tab.is-dirty .dlabsos-tab-close:focus-visible .dlabsos-tab-x {
            opacity: 1;
        }

        .dlabsos-tab.is-dirty:hover button.dlabsos-tab-close .dlabsos-tab-dot,
        .dlabsos-tab.is-dirty button.dlabsos-tab-close:focus-visible .dlabsos-tab-dot {
            display: none;
        }

        /* Size: sm */
        .size-sm .dlabsos-tab {
            padding: 0.25rem 0.5rem;
            font-size: var(--dlabsos-fs-sm);
        }
    }
</style>
