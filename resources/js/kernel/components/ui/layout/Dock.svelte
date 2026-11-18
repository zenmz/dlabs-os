<!--
  Dock — bar horizontal bergaya dock desktop (glass + hover-lift + active pill).
  Selaras dengan dock kernel (desktop/DockIcon.svelte) tapi untuk item BER-LABEL di
  dalam satu window — tab/section switcher yang "berasa" seperti dock, bukan tab
  garis-bawah biasa. @dlabsos/ui.

  Props:
    items  = [{ key, label, icon?, removable? }] — `icon` komponen Svelte (mis. lucide).
    active = key item yang aktif.
  Events:
    select (detail=key) saat item diklik; remove (detail=key) saat × item diklik.
  Slot:
    trailing — aksi ekstra di ujung kanan dock (mis. tombol "+").
-->
<script>
    import { createEventDispatcher } from 'svelte';
    import X from '@lucide/svelte/icons/x';
    import { t } from '../../../lib/i18n/index.js';

    export let items = [];
    export let active = null;

    const dispatch = createEventDispatcher();
</script>

<div class="dlabsos-dock" role="tablist">
    {#each items as item (item.key)}
        <div class="dlabsos-dock-item" class:is-active={active === item.key}>
            <button
                class="dlabsos-dock-btn"
                type="button"
                role="tab"
                aria-selected={active === item.key}
                on:click={() => dispatch('select', item.key)}
            >
                {#if item.icon}<svelte:component this={item.icon} size={13} strokeWidth={2} />{/if}
                <span class="dlabsos-dock-label">{item.label}</span>
            </button>
            {#if item.removable}
                <button
                    class="dlabsos-dock-x"
                    type="button"
                    aria-label={$t('ui.dock.remove', { label: item.label })}
                    on:click={() => dispatch('remove', item.key)}
                >
                    <X size={11} strokeWidth={2.2} />
                </button>
            {/if}
        </div>
    {/each}

    <slot name="trailing" />
</div>

<style>
@layer dlabsos.components {
    .dlabsos-dock {
        display: inline-flex;
        align-items: center;
        gap: var(--dlabsos-space-1);
        padding: var(--dlabsos-space-1);
        border-radius: var(--dlabsos-radius-full);
        background: var(--dlabsos-surface-soft);
        border: 1px solid var(--dlabsos-surface-border);
        backdrop-filter: blur(4px) saturate(180%);
        -webkit-backdrop-filter: blur(4px) saturate(180%);
        box-shadow: var(--dlabsos-shadow-md);
    }

    .dlabsos-dock-item {
        position: relative;
        display: inline-flex;
        align-items: center;
        border-radius: var(--dlabsos-radius-full);
        transition: transform 150ms ease, box-shadow 150ms ease, background 150ms ease;
    }

    .dlabsos-dock-btn {
        display: inline-flex;
        align-items: center;
        gap: 0.35rem;
        border: none;
        background: transparent;
        color: var(--dlabsos-text-muted);
        cursor: pointer;
        padding: 0.3rem 0.7rem;
        border-radius: var(--dlabsos-radius-full);
        font-size: var(--dlabsos-fs-xs);
        font-weight: var(--dlabsos-fw-semibold);
        white-space: nowrap;
    }

    /* Item removable: label geser sedikit supaya × tak menempel teks. */
    .dlabsos-dock-item:has(.dlabsos-dock-x) .dlabsos-dock-btn {
        padding-right: 0.35rem;
    }

    /* Hover-lift ala dock — versi horizontal: item NAIK, bukan geser samping
       (dock kernel vertikal pakai translateX; di sini sumbunya tegak). */
    .dlabsos-dock-item:hover {
        transform: translateY(-2px);
    }
    .dlabsos-dock-item:hover .dlabsos-dock-btn {
        color: var(--dlabsos-text);
    }

    /* Active: pill terisi + shadow, seperti segmen aktif / ikon dock terpilih. */
    .dlabsos-dock-item.is-active {
        background: var(--dlabsos-panel-bg);
        box-shadow: var(--dlabsos-shadow-sm);
    }
    .dlabsos-dock-item.is-active .dlabsos-dock-btn {
        color: var(--dlabsos-blue);
    }

    .dlabsos-dock-x {
        display: inline-flex;
        align-items: center;
        justify-content: center;
        border: none;
        background: transparent;
        color: var(--dlabsos-text-muted);
        cursor: pointer;
        padding: 0.15rem;
        margin-right: 0.25rem;
        border-radius: var(--dlabsos-radius-full);
    }
    .dlabsos-dock-x:hover { color: var(--dlabsos-danger); }
}
</style>
