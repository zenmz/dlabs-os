<script>
    import { onMount, onDestroy } from 'svelte';
    import LayoutGrid from '@lucide/svelte/icons/layout-grid';
    import Puzzle from '@lucide/svelte/icons/puzzle';
    import Upload from '@lucide/svelte/icons/upload';
    import Info from '@lucide/svelte/icons/info';
    import Trash2 from '@lucide/svelte/icons/trash-2';
    import Palette from '@lucide/svelte/icons/palette';
    import Check from '@lucide/svelte/icons/check';
    import Plug from '@lucide/svelte/icons/plug';
    import { Sidebar, NavItem, SettingsList, Row, resolveIcon, Button, Split, Content, EmptyState, Badge, Spinner } from '@dlabsos/ui';
    import { skin, setSkin } from '@dlabsos/kernel/desktop/skinStore.js';
    import { createApi } from './api.js';
    import McpPanel from './components/McpPanel.svelte';

    export let ctx;

    const api = createApi(ctx.apiBase);

    const CATEGORIES = [
        { key: 'widget', label: 'Widget', icon: LayoutGrid },
        { key: 'plugin', label: 'Plugin', icon: Puzzle },
        { key: 'appearance', label: 'Tampilan', icon: Palette },
        { key: 'mcp', label: 'MCP', icon: Plug },
        { key: 'install', label: 'Instal Paket', icon: Upload },
        { key: 'about', label: 'Tentang', icon: Info },
    ];

    // "Default" = tanpa skin (base + mode light/dark saja); tema terpasang menyusul
    // dari /api/themes. `$skin` = skin aktif (store kernel, sumbu terpisah dari mode).
    const DEFAULT_SKIN = { slug: 'default', name: 'Default', description: 'Tema bawaan DLabsOS (ikut mode terang/gelap).', swatch: [] };
    let themes = [];
    $: skinOptions = [DEFAULT_SKIN, ...themes];

    let active = 'widget';
    let widgets = [];
    let plugins = [];
    let selfSlug = 'dsystem';
    let loading = true;
    let error = '';

    let rebuild = { state: 'idle' };

    // Footer hanya muncul saat ada yang sedang/baru saja diterapkan. clearStatus()
    // bikin footer benar-benar hilang (bukan bar kosong), jadi body kembali penuh.
    $: if (!rebuild.state || rebuild.state === 'idle') {
        ctx.window.clearStatus();
    } else {
        ctx.window.setStatus({
            state: rebuild.state,
            left: rebuild.state === 'failed'
                ? [
                      { icon: 'circle-x', text: `Gagal menerapkan: ${rebuild.step}` },
                      rebuild.log && { text: `— ${rebuild.log}`, title: rebuild.log, tone: 'dim' },
                  ]
                : rebuild.state === 'done'
                  ? [{ icon: 'circle-check', text: 'Selesai — perubahan aktif.' }]
                  : [{
                        spinner: true,
                        text: `Menerapkan… ${rebuild.step ?? ''}${rebuild.total ? ` (${rebuild.index}/${rebuild.total})` : ''}`,
                    }],
        });
    }
    let pollTimer = null;
    let fileInput;
    let installing = false;

    $: rows = active === 'widget' ? widgets : plugins;
    $: busy = rebuild.state === 'queued' || rebuild.state === 'running';

    onMount(() => {
        load();
        loadThemes();
    });
    onDestroy(() => clearInterval(pollTimer));

    async function load() {
        loading = true;
        error = '';
        try {
            const data = await api.getItems();
            widgets = data.widgets ?? [];
            plugins = data.plugins ?? [];
            selfSlug = data.self ?? 'dsystem';
        } catch (e) {
            error = e.message;
        } finally {
            loading = false;
        }
    }

    // Tema = sumbu kernel (core /api/themes), bukan milik DSystem — jadi fetch
    // langsung, bukan lewat api.js (ctx.apiBase = /api/plugins/dsystem).
    async function loadThemes() {
        try {
            const res = await fetch('/api/themes', { headers: { Accept: 'application/json' } });
            const data = await res.json();
            themes = data.themes ?? [];
        } catch {
            /* biarkan cuma Default */
        }
    }

    function startPolling() {
        clearInterval(pollTimer);
        pollTimer = setInterval(async () => {
            try {
                rebuild = await api.rebuildStatus();
            } catch {
                /* biarkan status terakhir */
            }
            if (rebuild.state === 'done' || rebuild.state === 'failed') {
                clearInterval(pollTimer);
                if (rebuild.state === 'done') await load();
            }
        }, 1500);
    }

    async function handleUninstall(item) {
        const ok = await ctx.ui.confirm({
            message: `Copot ${item.type} "${item.name}"? File frontend${item.backend ? ' + backend' : ''}-nya akan dihapus.`,
            confirmWord: item.slug,
            confirmLabel: 'Uninstall',
        });
        if (!ok) return;

        let purge = false;
        if (item.hasMigrations) {
            purge = await ctx.ui.confirm({
                message: `"${item.name}" punya tabel database sendiri. Hapus tabelnya juga (permanen)? Batal = simpan data, cukup copot file.`,
                confirmLabel: 'Hapus data',
            });
        }

        try {
            rebuild = { state: 'queued', step: 'Menyiapkan…', index: 0, total: 4 };
            await api.uninstall({ type: item.type, slug: item.slug, purge });
            startPolling();
        } catch (e) {
            error = e.message;
            rebuild = { state: 'idle' };
        }
    }

    async function handleFile(e) {
        const file = e.target.files?.[0];
        e.target.value = '';
        if (!file) return;

        installing = true;
        error = '';
        try {
            rebuild = { state: 'queued', step: 'Menyalin paket…', index: 0, total: 4 };
            const res = await api.install(file);
            active = res.type === 'widget' ? 'widget' : 'plugin';
            startPolling();
        } catch (e2) {
            error = e2.message;
            rebuild = { state: 'idle' };
        } finally {
            installing = false;
        }
    }

    function iconFor(item) {
        return resolveIcon(item.icon ?? (item.type === 'widget' ? 'app-window' : 'puzzle'));
    }
</script>

<Split>
    <Sidebar key="dsystem">
        {#each CATEGORIES as cat}
            <NavItem icon={cat.icon} label={cat.label} active={active === cat.key} on:click={() => (active = cat.key)} />
        {/each}
    </Sidebar>

    <Content>
        {#if error}
            <div class="dsys-error">{error}</div>
        {/if}

        {#if active === 'widget' || active === 'plugin'}
            <header class="dsys-header">
                <h2>{active === 'widget' ? 'Widget Terpasang' : 'Plugin Terpasang'}</h2>
                <Button variant="primary" disabled={busy || installing} on:click={() => fileInput.click()}>
                    <Upload size={15} strokeWidth={2} /> Instal .zip
                </Button>
            </header>

            {#if loading}
                <EmptyState compact>Memuat…</EmptyState>
            {:else if rows.length === 0}
                <EmptyState compact>Belum ada {active} terpasang.</EmptyState>
            {:else}
                <SettingsList>
                    {#each rows as item (item.slug)}
                        <Row icon={iconFor(item)} title={item.name} description={item.description}>
                            <svelte:fragment slot="badges">
                                {#if item.backend}<Badge>backend</Badge>{/if}
                                {#if !item.removable}<Badge variant="accent">dilindungi</Badge>{/if}
                            </svelte:fragment>
                            <button
                                slot="trailing"
                                class="dsys-uninstall"
                                title={item.removable ? 'Uninstall' : 'Paket bawaan yang dilindungi — dibutuhkan untuk memulihkan sistem'}
                                disabled={!item.removable || busy}
                                on:click={() => handleUninstall(item)}
                            >
                                <Trash2 size={16} strokeWidth={1.9} />
                            </button>
                        </Row>
                    {/each}
                </SettingsList>
            {/if}
        {:else if active === 'appearance'}
            <header class="dsys-header"><h2>Tema</h2></header>
            <p class="dsys-about-note" style="margin: 0 0 0.7rem;">
                Tema (skin) berdiri sendiri dari mode terang/gelap — ia meng-override warna, radius, atau font
                di atas mode. Ganti seketika, tanpa rebuild.
            </p>
            <div class="dsys-skins">
                {#each skinOptions as opt (opt.slug)}
                    <button
                        class="dsys-skin"
                        class:is-active={$skin === opt.slug}
                        on:click={() => setSkin(opt.slug)}
                    >
                        <span class="dsys-skin-swatch">
                            {#if opt.swatch?.length}
                                {#each opt.swatch.slice(0, 3) as c}
                                    <span class="dsys-skin-chip" style="background:{c}"></span>
                                {/each}
                            {:else}
                                <span class="dsys-skin-chip dsys-skin-chip-default"></span>
                            {/if}
                        </span>
                        <span class="dsys-skin-body">
                            <span class="dsys-skin-name">{opt.name}</span>
                            {#if opt.description}<span class="dsys-skin-desc">{opt.description}</span>{/if}
                        </span>
                        {#if $skin === opt.slug}<Check size={16} strokeWidth={2.4} class="dsys-skin-check" />{/if}
                    </button>
                {/each}
            </div>
        {:else if active === 'mcp'}
            <McpPanel {api} />
        {:else if active === 'install'}
            <header class="dsys-header"><h2>Instal Paket</h2></header>
            <div class="dsys-install-card">
                <Upload size={28} strokeWidth={1.3} />
                <p>Pilih file <code>.zip</code> hasil <code>widget:pack</code> / <code>plugin:pack</code>. Tipe (widget/plugin) dideteksi otomatis dari manifest.</p>
                <Button variant="primary" disabled={busy || installing} on:click={() => fileInput.click()}>
                    <Upload size={15} strokeWidth={2} /> Pilih file .zip
                </Button>
            </div>
        {:else if active === 'about'}
            <header class="dsys-header"><h2>Tentang</h2></header>
            <SettingsList>
                <Row title="Widget terpasang">
                    <span slot="trailing" class="dsys-count">{widgets.length}</span>
                </Row>
                <Row title="Plugin terpasang">
                    <span slot="trailing" class="dsys-count">{plugins.length}</span>
                </Row>
            </SettingsList>
            <p class="dsys-about-note">
                Perubahan install/uninstall diterapkan otomatis: <code>npm run build</code>, <code>composer dump-autoload</code>,
                <code>migrate</code>, lalu <code>octane:reload</code> — berjalan di background lewat queue worker.
            </p>
        {/if}
    </Content>

    <input type="file" accept=".zip" bind:this={fileInput} on:change={handleFile} hidden />

</Split>

<style>
    /* Hanya gaya spesifik DSystem yang belum jadi primitive design system.
       Sidebar/nav/list/row/badge/statusbar/empty/code sudah dari @dlabsos/ui. */
    .dsys-header {
        display: flex;
        align-items: center;
        justify-content: space-between;
        margin-bottom: 0.6rem;
    }
    .dsys-header h2 {
        font-size: 0.85rem;
        font-weight: 700;
        margin: 0;
        color: var(--dlabsos-text);
    }
    .dsys-error {
        color: var(--dlabsos-danger);
        font-size: 0.75rem;
        margin: 0 0 0.5rem;
    }
    .dsys-count {
        color: var(--dlabsos-text-muted);
        font-variant-numeric: tabular-nums;
    }
    .dsys-uninstall {
        border: none;
        background: transparent;
        color: var(--dlabsos-text-muted);
        cursor: pointer;
        padding: 0.35rem;
        border-radius: var(--dlabsos-radius-md);
        display: flex;
        flex-shrink: 0;
    }
    .dsys-uninstall:hover:not(:disabled) {
        background: rgb(var(--dlabsos-danger-rgb) / 0.12);
        color: var(--dlabsos-danger);
    }
    .dsys-uninstall:disabled {
        opacity: 0.35;
        cursor: not-allowed;
    }
    .dsys-install-card {
        border: 1px dashed var(--dlabsos-panel-border);
        border-radius: var(--dlabsos-radius-md);
        padding: 1.75rem;
        text-align: center;
        color: var(--dlabsos-text-muted);
        display: flex;
        flex-direction: column;
        align-items: center;
        gap: 0.7rem;
    }
    .dsys-install-card p {
        margin: 0;
        max-width: 22rem;
        line-height: 1.5;
        font-size: 0.75rem;
    }
    .dsys-about-note {
        color: var(--dlabsos-text-muted);
        font-size: 0.7rem;
        line-height: 1.6;
        margin-top: 0.7rem;
    }

    /* Pemilih tema (skin) — kartu klik dgn swatch + indikator aktif. Reuse token
       inti supaya ikut bergaya di tema mana pun. */
    .dsys-skins {
        display: flex;
        flex-direction: column;
        gap: 0.4rem;
    }
    .dsys-skin {
        display: flex;
        align-items: center;
        gap: 0.7rem;
        width: 100%;
        text-align: left;
        padding: 0.6rem 0.7rem;
        background: var(--dlabsos-panel-bg-muted);
        border: 1px solid var(--dlabsos-panel-border);
        border-radius: var(--dlabsos-radius-md);
        cursor: pointer;
        color: var(--dlabsos-text);
    }
    .dsys-skin:hover {
        background: var(--dlabsos-surface-hover);
    }
    .dsys-skin.is-active {
        border-color: rgb(var(--dlabsos-blue-rgb) / 0.7);
        box-shadow: 0 0 0 1px rgb(var(--dlabsos-blue-rgb) / 0.35) inset;
    }
    .dsys-skin-swatch {
        display: inline-flex;
        flex-shrink: 0;
    }
    .dsys-skin-chip {
        width: 1.05rem;
        height: 1.05rem;
        border-radius: var(--dlabsos-radius-full);
        border: 1.5px solid var(--dlabsos-panel-bg);
        box-shadow: 0 0 0 1px var(--dlabsos-panel-border);
    }
    .dsys-skin-chip + .dsys-skin-chip {
        margin-left: -0.45rem;
    }
    .dsys-skin-chip-default {
        background: linear-gradient(135deg, var(--dlabsos-blue), var(--dlabsos-green));
    }
    .dsys-skin-body {
        display: flex;
        flex-direction: column;
        gap: 0.1rem;
        min-width: 0;
        flex: 1;
    }
    .dsys-skin-name {
        font-weight: 600;
        font-size: 0.78rem;
    }
    .dsys-skin-desc {
        font-size: 0.68rem;
        color: var(--dlabsos-text-muted);
        line-height: 1.4;
    }
    .dsys-skin :global(.dsys-skin-check) {
        color: var(--dlabsos-blue);
        flex-shrink: 0;
    }
</style>
