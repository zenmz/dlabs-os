<!--
  Pagination — navigasi antar halaman. Membungkus atom .dlabsos-pagination +
  tombol .dlabsos-btn-icon. bind:page (1-based). `total` = jumlah halaman. Emit
  'change' dengan nomor halaman baru. @dlabsos/ui.
-->
<script>
    import { t as tr } from '../../../lib/i18n/index.js';
    import { createEventDispatcher } from 'svelte';
    import ChevronLeft from '@lucide/svelte/icons/chevron-left';
    import ChevronRight from '@lucide/svelte/icons/chevron-right';
    import Button from '../primitives/Button.svelte';

    export let page = 1;
    export let total = 1;

    const dispatch = createEventDispatcher();
    function go(p) {
        const next = Math.min(total, Math.max(1, p));
        if (next !== page) {
            page = next;
            dispatch('change', next);
        }
    }
</script>

<div class="dlabsos-pagination">
    <Button iconOnly size="sm" type="button" disabled={page <= 1} aria-label={$tr('ui.pagination.prev')} on:click={() => go(page - 1)}>
        <ChevronLeft size={14} strokeWidth={2} />
    </Button>
    <span class="dlabsos-pagination-info">{page} / {total}</span>
    <Button iconOnly size="sm" type="button" disabled={page >= total} aria-label={$tr('ui.pagination.next')} on:click={() => go(page + 1)}>
        <ChevronRight size={14} strokeWidth={2} />
    </Button>
</div>

<style>
    @layer dlabsos.components {
        .dlabsos-pagination { display: inline-flex; align-items: center; gap: var(--dlabsos-space-1); }
        .dlabsos-pagination-info { font-size: var(--dlabsos-fs-sm); color: var(--dlabsos-text-muted); margin: 0 var(--dlabsos-space-2); }
    }
</style>
