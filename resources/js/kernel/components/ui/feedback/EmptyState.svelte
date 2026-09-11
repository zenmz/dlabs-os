<!--
  EmptyState — placeholder saat data kosong. Dua bentuk:
  • default: kolom terpusat (ikon + judul + deskripsi + aksi), atom .dlabsos-emptystate*.
  • compact: pesan-kosong inline ringan (satu baris redup), atom .dlabsos-empty —
    pakai `<EmptyState compact>Belum ada X.</EmptyState>` untuk daftar/panel kecil.
  Teks compact via prop `title` atau slot default. Aksi via slot `action`. @dlabsos/ui.
-->
<script>
    import { resolveIcon } from '../../icons.js';

    export let icon = null;
    export let title = '';
    export let description = '';
    export let compact = false;
    let className = '';
    export { className as class };

    $: IconCmp = typeof icon === 'string' ? resolveIcon(icon) : icon;
</script>

{#if compact}
    <p class="dlabsos-empty {className}">{#if title}{title}{:else}<slot />{/if}</p>
{:else}
    <div class="dlabsos-emptystate {className}">
        {#if IconCmp}
            <div class="dlabsos-emptystate-icon"><svelte:component this={IconCmp} size={32} strokeWidth={1.4} /></div>
        {/if}
        {#if title}<div class="dlabsos-emptystate-title">{title}</div>{/if}
        {#if description}<div class="dlabsos-emptystate-desc">{description}</div>{/if}
        <slot name="action" />
    </div>
{/if}

<style>
    @layer dlabsos.components {
    .dlabsos-emptystate {
        display: flex;
        flex-direction: column;
        align-items: center;
        text-align: center;
        gap: var(--dlabsos-space-2);
        padding: var(--dlabsos-space-6) var(--dlabsos-space-4);
        color: var(--dlabsos-text-muted);
    }
    .dlabsos-emptystate-icon { opacity: 0.5; }
    .dlabsos-emptystate-title { font-weight: 600; color: var(--dlabsos-text); font-size: var(--dlabsos-fs-md); }
    .dlabsos-emptystate-desc { font-size: var(--dlabsos-fs-sm); max-width: 22rem; }
    }
</style>
