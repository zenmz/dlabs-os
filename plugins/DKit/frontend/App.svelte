<script>
    import { Split, Sidebar, Content, NavItem, EmptyState, Input, Select } from '@dlabsos/ui';
    import { CATALOG, CATEGORIES, filterCatalog } from './catalog/index.js';
    import PreviewPanel from './components/PreviewPanel.svelte';

    export let ctx;

    let query = '';
    let category = 'all';
    let selectedId = CATALOG[0]?.id;

    $: results = filterCatalog(query, category);
    // Jaga selection tetap valid saat filter berubah.
    $: if (results.length && !results.some((c) => c.id === selectedId)) {
        selectedId = results[0].id;
    }
    $: selected = CATALOG.find((c) => c.id === selectedId) ?? null;
    $: categoryOptions = CATEGORIES.map((cat) => ({ value: cat.key, label: cat.label }));
</script>

<div class="dkit-app">
    <Split>
        <Sidebar key="dkit">
            <Input icon="search" type="search" placeholder="Cari komponen…" aria-label="Cari komponen" bind:value={query} />
            <Select size="sm" options={categoryOptions} bind:value={category} />

            <div class="dk-list">
                {#if results.length}
                    {#each results as c}
                        <NavItem
                            icon={CATEGORIES.find((x) => x.key === c.category)?.icon}
                            label={c.name}
                            active={selectedId === c.id}
                            on:click={() => (selectedId = c.id)}
                        />
                    {/each}
                {:else}
                    <EmptyState compact>Tak ada komponen cocok "{query}".</EmptyState>
                {/if}
            </div>

            <div class="dk-count">{results.length} / {CATALOG.length} komponen</div>
        </Sidebar>

        <Content class="dk-main">
            {#if selected}
                {#key selected.id}
                    <PreviewPanel entry={selected} {ctx} />
                {/key}
            {:else}
                <EmptyState compact>Pilih komponen dari daftar.</EmptyState>
            {/if}
        </Content>
    </Split>
</div>

<style>
    /* .dk-main diteruskan ke <Content> (elemen dirender komponen anak) → butuh
       :global agar override padding kena; .dlabsos-content default padding 0.75rem
       tak diinginkan karena PreviewPanel sudah punya padding sendiri. */
    :global(.dk-main) { padding: 0; }

    .dkit-app {
        height: 100%;
    }

    /* `width` (bukan flex-basis) supaya lebar hasil seret — dipasang inline oleh
       Sidebar.svelte — tetap menang atas default ini. Discope ke .dkit-app biar
       tak bocor ke instance <Sidebar> plugin lain (pola sama dengan dchitchat). */
    .dkit-app :global(.dlabsos-sidebar) {
        width: 15rem;
        gap: var(--dlabsos-space-2);
    }

    .dk-list {
        flex: 1 1 auto;
        min-height: 0;
        overflow-y: auto;
        display: flex;
        flex-direction: column;
        gap: 0.1rem;
    }
    .dk-count {
        margin-top: var(--dlabsos-space-2);
        padding-top: var(--dlabsos-space-2);
        border-top: 1px solid var(--dlabsos-divider-solid);
        font-size: var(--dlabsos-fs-xs);
        color: var(--dlabsos-text-muted);
    }
</style>
