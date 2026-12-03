<script>
    import { onMount } from 'svelte';
    import LayoutGrid from '@lucide/svelte/icons/layout-grid';
    import Puzzle from '@lucide/svelte/icons/puzzle';
    import Upload from '@lucide/svelte/icons/upload';
    import Info from '@lucide/svelte/icons/info';
    import Trash2 from '@lucide/svelte/icons/trash-2';
    import Palette from '@lucide/svelte/icons/palette';
    import Check from '@lucide/svelte/icons/check';
    import Plug from '@lucide/svelte/icons/plug';
    import ShieldCheck from '@lucide/svelte/icons/shield-check';
    import RefreshCw from '@lucide/svelte/icons/refresh-cw';
    import Activity from '@lucide/svelte/icons/activity';
    import Network from '@lucide/svelte/icons/network';
    import Monitor from '@lucide/svelte/icons/monitor';
    import { Sidebar, NavItem, SettingsList, Row, Slider, resolveIcon, Button, Split, Content, EmptyState, Badge, Spinner, PageHeader, SectionTitle, createNavHistory } from '@dlabsos/ui';
    import { skin, setSkin } from '@dlabsos/kernel/desktop/skinStore.js';
    import { glass, setGlass, resetGlass, defaultOpacity, DEFAULT_BLUR } from '@dlabsos/kernel/desktop/glassStore.js';
    import { resolvedTheme } from '@dlabsos/kernel/desktop/themeStore.js';
    import { currentDisplay, displayMode, setDisplayMode } from '@dlabsos/kernel/desktop/displayModeStore.js';
    import { resolveDescription } from '@dlabsos/kernel/lib/packageText.js';
    import { createApi } from './api.js';
    import McpPanel from './components/McpPanel.svelte';
    import LicensePanel from './components/LicensePanel.svelte';
    import UpdatePanel from './components/UpdatePanel.svelte';
    import DaemonPanel from './components/DaemonPanel.svelte';
    import P2pTrustPanel from './components/P2pTrustPanel.svelte';
    import PermissionReview from './components/PermissionReview.svelte';

    export let ctx;

    const t = ctx.t;
    const { locale, availableLocales, setLocale } = ctx.i18n;

    const api = createApi(ctx.apiBase);

    // Liquid Glass sliders: transparency is shown as 100 - opacity%, the store keeps opacity 0..1.
    const reducedTransparency = window.matchMedia('(prefers-reduced-transparency: reduce)').matches;
    $: glassOpacity = $glass?.opacity ?? defaultOpacity($resolvedTheme);
    $: glassBlur = $glass?.blur ?? DEFAULT_BLUR;
    $: glassTransparency = Math.round((1 - glassOpacity) * 100);
    const onTransparency = (e) => setGlass({ opacity: (100 - Number(e.target.value)) / 100, blur: glassBlur });
    const onGlassBlur = (e) => setGlass({ opacity: glassOpacity, blur: Number(e.target.value) });

    const CATEGORIES = [
        { key: 'widget', labelKey: 'nav.widget', icon: LayoutGrid },
        { key: 'plugin', labelKey: 'nav.plugin', icon: Puzzle },
        { key: 'appearance', labelKey: 'nav.appearance', icon: Palette },
        { key: 'displays', labelKey: 'nav.displays', icon: Monitor },
        { key: 'daemons', labelKey: 'nav.daemons', icon: Activity },
        { key: 'p2p', labelKey: 'nav.p2p', icon: Network },
        { key: 'mcp', labelKey: 'nav.mcp', icon: Plug },
        { key: 'license', labelKey: 'nav.license', icon: ShieldCheck },
        { key: 'updates', labelKey: 'nav.updates', icon: RefreshCw },
        { key: 'install', labelKey: 'nav.installPackage', icon: Upload },
        { key: 'about', labelKey: 'nav.about', icon: Info },
    ];

    // "Default" = no skin (base + light/dark mode only); installed themes follow from /api/themes
    $: DEFAULT_SKIN = { slug: 'default', name: 'Default', description: $t('theme.defaultDescription'), swatch: [] };

    function localeName(code) {
        try {
            return new Intl.DisplayNames([code], { type: 'language' }).of(code) || code;
        } catch {
            return code;
        }
    }
    let themes = [];
    $: skinOptions = [DEFAULT_SKIN, ...themes];

    const initialSection = CATEGORIES.some((c) => c.key === ctx?.args?.section) ? ctx.args.section : 'widget';
    const nav = createNavHistory(initialSection);
    $: active = $nav.current;
    let licensePanel;

    $: pageTitle = active === 'widget' ? $t('list.installedWidgets')
        : active === 'plugin' ? $t('list.installedPlugins')
        : $t(CATEGORIES.find((cat) => cat.key === active).labelKey);
    let widgets = [];
    let plugins = [];
    let selfSlug = 'dsystem';
    let loading = true;
    let error = '';

    let fileInput;
    let installing = false;
    let uninstalling = false;

    $: rows = active === 'widget' ? widgets : plugins;
    $: busy = installing || uninstalling;

    onMount(() => {
        load();
        loadThemes();
    });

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

    // themes are a kernel axis (core /api/themes), so fetch directly instead of via api.js
    async function loadThemes() {
        try {
            const res = await fetch('/api/themes', { headers: { Accept: 'application/json' } });
            const data = await res.json();
            themes = data.themes ?? [];
        } catch {
            /* keep Default only */
        }
    }

    async function handleUninstall(item) {
        const ok = await ctx.ui.confirm({
            message: $t('confirm.uninstallMessage', {
                type: item.type,
                name: item.name,
                backendSuffix: item.backend ? $t('confirm.backendSuffix') : '',
            }),
            confirmWord: item.slug,
            confirmLabel: $t('confirm.uninstallLabel'),
        });
        if (!ok) return;

        let purge = false;
        if (item.hasMigrations) {
            purge = await ctx.ui.confirm({
                message: $t('confirm.purgeMessage', { name: item.name }),
                confirmLabel: $t('confirm.purgeLabel'),
            });
        }

        uninstalling = true;
        try {
            await api.uninstall({ type: item.type, slug: item.slug, purge });
            await load();
            window.dispatchEvent(new CustomEvent('dlabs:packages-changed'));
        } catch (e) {
            error = e.message;
        } finally {
            uninstalling = false;
        }
    }

    async function handleFile(e) {
        const file = e.target.files?.[0];
        e.target.value = '';
        if (!file) return;

        installing = true;
        error = '';
        try {
            const pkg = await api.inspect(file);
            if (!pkg.compatible) {
                error = pkg.reason;
                return;
            }
            const accepted = await ctx.ui.dialog({
                title: $t('review.title'),
                component: PermissionReview,
                props: { t, pkg },
                actions: [
                    { label: $t('review.cancel'), onClick: (close) => close(false) },
                    { label: $t('review.install'), variant: 'primary', submit: true, onClick: (close) => close(true) },
                ],
            });
            if (accepted !== true) return;

            // Approving the review is the host-permission consent the installer requires.
            const res = await api.install(file, true);
            nav.push(res.type === 'widget' ? 'widget' : 'plugin');
            await load();
            window.dispatchEvent(new CustomEvent('dlabs:packages-changed'));
        } catch (e2) {
            error = e2.message;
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
            <NavItem icon={cat.icon} label={$t(cat.labelKey)} active={active === cat.key} on:click={() => nav.push(cat.key)} />
        {/each}
    </Sidebar>

    <Content>
        <PageHeader title={pageTitle} canBack={$nav.canBack} canForward={$nav.canForward} on:back={nav.back} on:forward={nav.forward}>
            <svelte:fragment slot="actions">
                {#if active === 'widget' || active === 'plugin'}
                    <Button variant="primary" disabled={busy || installing} on:click={() => fileInput.click()}>
                        <Upload size={15} strokeWidth={2} /> {$t('list.installZip')}
                    </Button>
                {:else if active === 'license'}
                    <Button variant="ghost" icon={RefreshCw} on:click={() => licensePanel?.load()}>{$t('license.reload')}</Button>
                {/if}
            </svelte:fragment>
        </PageHeader>

        {#if error}
            <div class="dsys-error">{error}</div>
        {/if}

        {#if active === 'widget' || active === 'plugin'}
            {#if loading}
                <EmptyState compact>{$t('common.loading')}</EmptyState>
            {:else if rows.length === 0}
                <EmptyState compact>{$t('list.emptyInstalled', { type: active })}</EmptyState>
            {:else}
                <SettingsList>
                    {#each rows as item (item.slug)}
                        <Row icon={iconFor(item)} title={item.name} description={resolveDescription(item, item.slug, $locale)}>
                            <svelte:fragment slot="badges">
                                {#if item.backend}<Badge>backend</Badge>{/if}
                                {#if !item.removable}<Badge variant="accent">{$t('item.protectedBadge')}</Badge>{/if}
                            </svelte:fragment>
                            <button
                                slot="trailing"
                                class="dsys-uninstall"
                                title={item.removable ? $t('item.uninstallTitle') : $t('item.protectedTooltip')}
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
            <SectionTitle text={$t('appearance.themeHeading')} />
            <p class="dsys-about-note" style="margin: 0 0 0.7rem;">
                {$t('appearance.themeDescription')}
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

            <SectionTitle text={$t('appearance.glassHeading')} style="margin-top: 1.1rem;" />
            <p class="dsys-about-note" style="margin: 0 0 0.7rem;">
                {reducedTransparency ? $t('appearance.glassReduced') : $t('appearance.glassDescription')}
            </p>
            <SettingsList>
                <Row title={$t('appearance.glassTransparency')} value="{glassTransparency}%">
                    <div slot="trailing" class="dsys-glass-slider" on:input={onTransparency}>
                        <Slider value={glassTransparency} min={0} max={100} disabled={reducedTransparency} />
                    </div>
                </Row>
                <Row title={$t('appearance.glassBlur')} value="{glassBlur}px">
                    <div slot="trailing" class="dsys-glass-slider" on:input={onGlassBlur}>
                        <Slider value={glassBlur} min={0} max={24} disabled={reducedTransparency} />
                    </div>
                </Row>
            </SettingsList>
            <button type="button" class="dsys-glass-reset" on:click={resetGlass} disabled={!$glass}>{$t('appearance.glassReset')}</button>

            <SectionTitle text={$t('appearance.languageHeading')} style="margin-top: 1.1rem;" />
            <p class="dsys-about-note" style="margin: 0 0 0.7rem;">
                {$t('appearance.languageDescription')}
            </p>
            <div class="dsys-skins">
                {#each $availableLocales as code (code)}
                    <button
                        class="dsys-skin"
                        class:is-active={$locale === code}
                        on:click={() => setLocale(code)}
                    >
                        <span class="dsys-skin-body">
                            <span class="dsys-skin-name">{localeName(code)}</span>
                        </span>
                        {#if $locale === code}<Check size={16} strokeWidth={2.4} class="dsys-skin-check" />{/if}
                    </button>
                {/each}
            </div>
        {:else if active === 'displays'}
            <SectionTitle text={$t('displays.heading')} />
            <p class="dsys-about-note" style="margin: 0 0 0.7rem;">
                {$t('displays.description')}
            </p>
            <div class="dsys-skins">
                {#each ['mirror', 'extend'] as mode (mode)}
                    <button
                        class="dsys-skin"
                        class:is-active={$displayMode === mode}
                        on:click={() => setDisplayMode(mode)}
                    >
                        <span class="dsys-skin-body">
                            <span class="dsys-skin-name">{$t(`displays.${mode}`)}</span>
                            <span class="dsys-skin-desc">{$t(`displays.${mode}Description`)}</span>
                        </span>
                        {#if $displayMode === mode}<Check size={16} strokeWidth={2.4} class="dsys-skin-check" />{/if}
                    </button>
                {/each}
            </div>
            {#if $displayMode === 'extend'}
                <p class="dsys-about-note" style="margin: 0.7rem 0 0;">
                    {$currentDisplay ? $t('displays.thisTab', { n: $currentDisplay }) : $t('displays.settling')}
                </p>
            {/if}
        {:else if active === 'daemons'}
            <DaemonPanel {ctx} />
        {:else if active === 'p2p'}
            <P2pTrustPanel />
        {:else if active === 'mcp'}
            <McpPanel {api} />
        {:else if active === 'license'}
            <LicensePanel bind:this={licensePanel} />
        {:else if active === 'updates'}
            <UpdatePanel {api} />
        {:else if active === 'install'}
            <div class="dsys-install-card">
                <Upload size={28} strokeWidth={1.3} />
                <p>
                    {$t('install.descriptionPrefix')} <code>.zip</code> {$t('install.descriptionMid')}
                    <code>widget:pack</code> / <code>plugin:pack</code>. {$t('install.descriptionSuffix')}
                </p>
                <Button variant="primary" disabled={busy || installing} on:click={() => fileInput.click()}>
                    <Upload size={15} strokeWidth={2} /> {$t('install.chooseFile')}
                </Button>
            </div>
        {:else if active === 'about'}
            <SettingsList>
                <Row title={$t('about.installedWidgets')}>
                    <span slot="trailing" class="dsys-count">{widgets.length}</span>
                </Row>
                <Row title={$t('about.installedPlugins')}>
                    <span slot="trailing" class="dsys-count">{plugins.length}</span>
                </Row>
            </SettingsList>
            <p class="dsys-about-note">
                {$t('about.autoApplyPrefix')} <code>npm run build</code>, <code>composer dump-autoload</code>,
                <code>migrate</code>, {$t('about.autoApplyThen')} <code>octane:reload</code> {$t('about.autoApplySuffix')}
            </p>
        {/if}
    </Content>

    <input type="file" accept=".zip" bind:this={fileInput} on:change={handleFile} hidden />

</Split>

<style>
    /* DSystem-specific styles not yet covered by design system primitives. */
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

    .dsys-glass-slider {
        width: 10rem;
    }
    .dsys-glass-reset {
        margin-top: 0.5rem;
        border: none;
        background: none;
        padding: 0.25rem 0;
        font: inherit;
        font-size: 0.75rem;
        font-weight: 500;
        color: var(--dlabsos-text);
        cursor: pointer;
        border-radius: var(--dlabsos-radius-sm);
    }
    .dsys-glass-reset:hover:not(:disabled) {
        color: var(--dlabsos-blue);
        text-decoration: underline;
        text-underline-offset: 2px;
    }
    .dsys-glass-reset:focus-visible {
        outline: 2px solid var(--dlabsos-blue);
        outline-offset: 2px;
    }
    .dsys-glass-reset:disabled {
        color: var(--dlabsos-text-muted);
        cursor: default;
    }

    /* Skin picker: clickable cards with swatch + active indicator, reusing core tokens. */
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
