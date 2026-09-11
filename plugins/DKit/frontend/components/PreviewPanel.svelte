<!--
  PreviewPanel — panel kanan galeri: header (nama + kategori + deskripsi),
  daftar backedBy, preview live tiap varian, dan tabel props. Untuk entri kernel
  (component:null + demo) preview = tombol pemicu yang memanggil ctx.ui.* — bukan
  komponen live, sesuai kontrak (jangan bikin modal sendiri).
-->
<script>
    import { Badge, Button, Muted, SectionTitle, CodeBlock, Tag, Tooltip, EmptyState } from '@dlabsos/ui';

    export let entry;
    export let ctx;

    // --- Contoh implementasi (untuk manusia): "Cara pakai" + "Override" ---
    // Rangkai props varian pertama jadi atribut Svelte.
    function attrsFrom(props) {
        return Object.entries(props || {})
            .map(([k, v]) => {
                if (typeof v === 'string') return `${k}="${v}"`;
                if (typeof v === 'boolean') return v ? k : `${k}={false}`;
                return `${k}={${JSON.stringify(v)}}`;
            })
            .join(' ');
    }
    // Cuplikan "cara pakai" — di-generate dari nama + varian pertama (nol tulis manual).
    function buildUsage(e) {
        if (e.layer === 'kernel') {
            if (e.demo === 'toast') return `ctx.ui.toast({ message: 'Tersimpan', variant: 'success' });`;
            if (e.demo === 'confirm') return `const ok = await ctx.ui.confirm({ message: 'Lanjutkan?' });`;
            if (e.demo === 'dialog') return `ctx.ui.dialog({ title: '${e.name}', component: BodyKu, props: {} });`;
            return `// ${e.name}: surface kernel — lihat backedBy untuk cara pakai.`;
        }
        if (!e.component) return '';
        const v = e.variants?.[0];
        const attrs = attrsFrom(v?.props);
        const slot = v?.slot ?? '';
        const tag = slot
            ? `<${e.name}${attrs ? ' ' + attrs : ''}>${slot}</${e.name}>`
            : `<${e.name}${attrs ? ' ' + attrs : ''} />`;
        return `import { ${e.name} } from '@dlabsos/ui';\n\n${tag}`;
    }
    // Root class untuk contoh override: rootClass eksplisit → kelas dari backedBy → fallback.
    function rootClassOf(e) {
        if (e.rootClass) return e.rootClass;
        const fromBacked = (e.backedBy || []).find((b) => b.startsWith('.dlabsos-'));
        return fromBacked ? fromBacked.slice(1) : `dlabsos-${e.id}`;
    }
    function buildOverride(e) {
        const cls = rootClassOf(e);
        return `/* di <style> plugin/widget — di-scope ke plugin biar tak bocor.\n   Berkat @layer, menang tanpa perang spesifisitas / !important. */\n.my-plugin :global(.${cls}) {\n    border-radius: 0; /* mis. ganti gaya default */\n}`;
    }

    $: usageCode = buildUsage(entry);
    // Override hanya bila root class benar-benar diketahui (rootClass eksplisit atau
    // class di backedBy) — hindari contoh salah untuk entri tanpa root class (mis. Icon).
    $: hasRootClass = !!entry.rootClass || (entry.backedBy || []).some((b) => b.startsWith('.'));
    $: showOverride = (entry.layer === 'component' || entry.layer === 'utility') && hasRootClass;

    // Label lapisan design system (native / utility / komponen scoped / kernel).
    // `variant` dipilih supaya warnanya persis sama dengan skema lama (native=biru,
    // utility=hijau, component=netral, kernel=oranye) — sekarang dari token Badge,
    // bukan warna hardcode.
    const LAYER_META = {
        native: { label: 'Native', variant: 'accent', hint: 'Elemen HTML polos yang bergaya otomatis dari baseline app.css.' },
        utility: { label: 'Utility', variant: 'success', hint: 'Render class utility atom .dlabsos-* global (lapisan bersama).' },
        component: { label: 'Komponen', variant: 'neutral', hint: 'Komponen @dlabsos/ui dengan CSS scoped di file-nya sendiri.' },
        kernel: { label: 'Kernel', variant: 'warn', hint: 'Surface milik core, dipanggil lewat ctx.ui.* (bukan komponen import).' },
    };
    // Contoh "HTML polos" untuk entri native (menegaskan elemen langsung bergaya).
    const NATIVE_TAG = {
        input: 'input', textarea: 'textarea', select: 'select', slider: 'range',
        datepicker: 'date', colorpicker: 'color', kbd: 'kbd', table: 'table', daterange: 'daterange',
    };

    async function runDemo(demo) {
        if (demo === 'confirm') {
            const ok = await ctx.ui.confirm({
                message: 'Ini contoh ctx.ui.confirm — lanjutkan?',
                confirmLabel: 'Lanjut',
            });
            await ctx.ui.dialog({
                title: 'Hasil confirm',
                props: { text: ok ? 'Kamu menekan "Lanjut" (true).' : 'Kamu membatalkan (false).' },
                component: ResultBody,
            });
        } else if (demo === 'dialog') {
            await ctx.ui.dialog({
                title: 'Contoh Dialog',
                component: ResultBody,
                props: { text: 'Body ini komponen milik plugin yang dirender oleh DialogHost core. Backdrop, drag, dan tombol tutup diurus kernel.' },
            });
        } else if (demo === 'toast') {
            // Picu beberapa supaya stack + expand-on-hover kelihatan (ala macOS).
            ctx.ui.toast?.({ variant: 'success', title: 'Tersimpan', message: 'Perubahan berhasil disimpan.' });
            ctx.ui.toast?.({ variant: 'info', message: 'Menyinkronkan konfigurasi…' });
            ctx.ui.toast?.({ variant: 'warn', title: 'Perhatian', message: 'Sertifikat kedaluwarsa 3 hari lagi.' });
            ctx.ui.toast?.({ variant: 'danger', title: 'Gagal', message: 'Port 80 sudah dipakai.', duration: 0 });
        }
    }

    // Body sederhana untuk demo dialog (didefinisikan inline via komponen kecil).
    import ResultBody from './DemoDialogBody.svelte';
    import { Popover, ContextMenu, Grid, GridItem, Stack, Card, Chip, Carousel, VirtualList, DockPanel, DataGridVirtual, Kanban, FloatingPanel, DockLayout } from '@dlabsos/ui';

    let dockZones = [
        { id: 'left', title: 'Kiri', items: [{ id: 'explorer', title: 'Explorer' }, { id: 'search', title: 'Search' }] },
        { id: 'right', title: 'Kanan', items: [{ id: 'outline', title: 'Outline' }] },
    ];

    // Data demo untuk komponen yang butuh slot/data besar.
    const vlistItems = Array.from({ length: 10000 }, (_, i) => `Baris #${i + 1}`);
    const dockTabs = [{ id: 'explorer', label: 'Explorer' }, { id: 'output', label: 'Output' }, { id: 'terminal', label: 'Terminal' }];
    const dgvCols = [
        { key: 'id', label: '#', sortable: true, width: '4rem', align: 'right' },
        { key: 'name', label: 'Nama', sortable: true },
        { key: 'size', label: 'Size KB', sortable: true, align: 'right' },
    ];
    const dgvRows = Array.from({ length: 5000 }, (_, i) => ({ id: i + 1, name: `asset-${i + 1}.js`, size: (i * 7) % 900 }));
    let kanbanCols = [
        { id: 'todo', title: 'To Do', items: [{ id: 't1', title: 'Setup Nginx' }, { id: 't2', title: 'Buat DB' }] },
        { id: 'doing', title: 'Doing', items: [{ id: 't3', title: 'Design system' }] },
        { id: 'done', title: 'Done', items: [{ id: 't4', title: 'Deploy Octane' }] },
    ];
</script>

<div class="dk-preview">
    <header class="dk-head">
        <div class="dk-head-title">
            <h2>{entry.name}</h2>
            {#if entry.layer && LAYER_META[entry.layer]}
                <Tooltip text={LAYER_META[entry.layer].hint}>
                    <Badge variant={LAYER_META[entry.layer].variant} text={LAYER_META[entry.layer].label} />
                </Tooltip>
            {/if}
            {#if entry.category !== 'overview'}<Badge variant="accent" text={entry.category} />{/if}
            {#if entry.status === 'planned'}<Badge text="direncanakan" />{/if}
        </div>
        <p class="dk-desc">{entry.description}</p>
        {#if entry.backedBy?.length}
            <div class="dk-backed">
                {#each entry.backedBy as b}
                    <Tag><code>{b}</code></Tag>
                {/each}
            </div>
        {/if}
    </header>

    {#if entry.body === 'overview'}
        <section class="dk-section dk-overview">
            <p class="dk-ov-lead">Tiap elemen di kit ini berdiri di atas salah satu dari <strong>tiga lapis</strong> — dari HTML polos, naik ke atom utility, sampai komponen penuh. Badge lapisan di judul tiap komponen menandai yang mana.</p>

            <ol class="dk-ov-stack">
                <li class="dk-ov-layer dk-ov-native">
                    <div class="dk-ov-head">
                        <Badge variant={LAYER_META.native.variant} text={LAYER_META.native.label} />
                        <code class="dk-ov-src">@layer base</code>
                    </div>
                    <p><strong>Elemen HTML polos</strong> bergaya otomatis dari baseline di <code>app.css</code> — <code>&lt;input&gt;</code>, <code>&lt;select&gt;</code>, <code>&lt;textarea&gt;</code>, <code>&lt;table&gt;</code>, <code>&lt;kbd&gt;</code>, <code>&lt;input type=range&gt;</code> — tanpa satu class pun.</p>
                    <div class="dk-ov-demo">
                        <span class="dk-ov-demo-tag">contoh</span>
                        <input placeholder="input native, tanpa class" />
                    </div>
                    <p class="dk-ov-spec">Spesifisitas element <code>(0,0,1)</code> — menang atas preflight Tailwind, kalah dari class &amp; scoped.</p>
                </li>
                <li class="dk-ov-layer dk-ov-utility">
                    <div class="dk-ov-head">
                        <Badge variant={LAYER_META.utility.variant} text={LAYER_META.utility.label} />
                        <code class="dk-ov-src">@layer components</code>
                    </div>
                    <p><strong>Atom utility global</strong> <code>.dlabsos-*</code> — bahan baku lintas plugin (badge, tag, muted, row, sidebar, split, …). Dipakai lewat wrapper tipis (<code>&lt;Badge&gt;</code>, <code>&lt;Tag&gt;</code>, <code>&lt;Row&gt;</code>) yang meng-emit class-nya.</p>
                    <div class="dk-ov-demo">
                        <span class="dk-ov-demo-tag">contoh</span>
                        <Badge variant="accent" text="UTILITY" />
                        <Tag>bahan baku</Tag>
                    </div>
                    <p class="dk-ov-spec">Spesifisitas class <code>(0,1,0)</code> — menang atas native.</p>
                </li>
                <li class="dk-ov-layer dk-ov-component">
                    <div class="dk-ov-head">
                        <Badge variant={LAYER_META.component.variant} text={LAYER_META.component.label} />
                        <code class="dk-ov-src">@layer dlabsos.components</code>
                    </div>
                    <p><strong>Komponen scoped</strong> <code>@dlabsos/ui</code> — punya perilaku &amp; struktur (Button, Card, Tabs, DataGrid, …), CSS di <code>&lt;style&gt;</code> berlayer. Impor dari barrel <code>@dlabsos/ui</code>.</p>
                    <div class="dk-ov-demo">
                        <span class="dk-ov-demo-tag">contoh</span>
                        <Button variant="primary" size="sm">Komponen</Button>
                    </div>
                    <p class="dk-ov-spec">Berlayer → plugin/widget bisa override cukup <code>:global(.dlabsos-*)</code>, tanpa perang spesifisitas.</p>
                </li>
            </ol>

            <div class="dk-ov-rule">
                <SectionTitle>Kapan pakai yang mana</SectionTitle>
                <ul>
                    <li><strong>Native</strong> — form control &amp; tabel dasar. Cukup tulis elemen HTML; jangan tambah class.</li>
                    <li><strong>Utility</strong> — atom kecil lintas plugin. Pakai wrapper (<code>&lt;Tag&gt;</code>, <code>&lt;Muted&gt;</code>), bukan <code>class="dlabsos-*"</code> mentah.</li>
                    <li><strong>Komponen</strong> — apa pun yang punya perilaku/struktur. Selalu impor dari <code>@dlabsos/ui</code>.</li>
                </ul>
                <p class="dk-note">Plugin pihak-ketiga yang masih mengirim <code>.dlabsos-input/table/btn</code> mentah akan patah — class itu sudah hilang (diserap native / dipindah scoped).</p>
            </div>
        </section>
    {:else if entry.status === 'planned'}
        <section class="dk-section">
            <EmptyState
                icon="puzzle"
                title="Belum dibangun — masih di roadmap."
                description={entry.source ? `Kiblat / asal pola: ${entry.source}` : ''}
            />
        </section>
    {:else}
    <section class="dk-section">
        <SectionTitle>Preview</SectionTitle>
        <p class="dk-note">Preview mengikuti tema desktop aktif (light/dark). Ganti tema lewat menu desktop untuk melihat keduanya.</p>

        {#if entry.layer === 'native' && NATIVE_TAG[entry.id]}
            <div class="dk-native-demo">
                <div class="dk-variant-label">HTML polos — tanpa class, langsung bergaya baseline</div>
                <div class="dk-stage">
                    {#if NATIVE_TAG[entry.id] === 'input'}
                        <input placeholder="input native" />
                    {:else if NATIVE_TAG[entry.id] === 'textarea'}
                        <textarea rows="2" placeholder="textarea native"></textarea>
                    {:else if NATIVE_TAG[entry.id] === 'select'}
                        <select><option>Opsi native</option><option>Dua</option></select>
                    {:else if NATIVE_TAG[entry.id] === 'range'}
                        <input type="range" value="50" />
                    {:else if NATIVE_TAG[entry.id] === 'date'}
                        <input type="date" value="2026-07-20" />
                    {:else if NATIVE_TAG[entry.id] === 'daterange'}
                        <input type="date" value="2026-07-01" /> <span class="dk-native-sep">→</span> <input type="date" value="2026-07-20" />
                    {:else if NATIVE_TAG[entry.id] === 'color'}
                        <input type="color" value="#2088c3" />
                    {:else if NATIVE_TAG[entry.id] === 'kbd'}
                        <kbd>⌘</kbd> <kbd>K</kbd>
                    {:else if NATIVE_TAG[entry.id] === 'table'}
                        <table><thead><tr><th>Nama</th><th>Port</th></tr></thead><tbody><tr><td>nginx</td><td>80</td></tr><tr><td>redis</td><td>6379</td></tr></tbody></table>
                    {/if}
                </div>
                <p class="dk-note">Komponen <code>&lt;{entry.name}&gt;</code> di bawah menambah binding, state & aksesibilitas di atas elemen native ini.</p>
            </div>
        {/if}

        {#if entry.demo}
            <div class="dk-stage">
                <Button variant="primary" on:click={() => runDemo(entry.demo)}>
                    Coba {entry.name.toLowerCase()}
                </Button>
            </div>
        {:else if entry.component}
            <div class="dk-variants">
                {#each entry.variants as v}
                    <div class="dk-variant">
                        <div class="dk-variant-label">{v.label}</div>
                        <div class="dk-stage">
                            {#if entry.id === 'statusbar'}
                                <div class="dk-statusbar-frame">
                                    <svelte:component this={entry.component} {...v.props}>{v.slot ?? ''}</svelte:component>
                                </div>
                            {:else if entry.id === 'splitpane'}
                                <div class="dk-splitpane-frame">
                                    <svelte:component this={entry.component} {...v.props}>{v.slot ?? ''}</svelte:component>
                                </div>
                            {:else if entry.id === 'popover'}
                                <Popover>
                                    <Button slot="trigger" variant="secondary">Buka popover</Button>
                                    <div style="font-size:0.8rem">Ini isi Popover — panel mengambang non-modal. Klik di luar untuk menutup.</div>
                                </Popover>
                            {:else if entry.id === 'contextmenu'}
                                <ContextMenu items={[{ label: 'Buka', icon: 'app-window' }, { label: 'Ganti nama' }, { separator: true }, { label: 'Hapus', danger: true }]}>
                                    <div style="padding:1.5rem 2rem; border:1px dashed var(--dlabsos-panel-border); border-radius:var(--dlabsos-radius-md); color:var(--dlabsos-text-muted); font-size:0.8rem">Klik-kanan di sini</div>
                                </ContextMenu>
                            {:else if entry.id === 'grid'}
                                <div style="width:100%">
                                    <Grid min="7rem">
                                        {#each ['Nginx', 'Redis', 'PHP-FPM', 'Octane', 'Supervisor', 'SQLite'] as t}
                                            <Card title={t}>Kartu reflow otomatis.</Card>
                                        {/each}
                                    </Grid>
                                </div>
                            {:else if entry.id === 'griditem'}
                                <div style="width:100%">
                                    <Grid cols={3}>
                                        <GridItem span={2}><Card title="span 2">Membentang 2 kolom.</Card></GridItem>
                                        <GridItem span={1}><Card title="span 1">Kolom biasa.</Card></GridItem>
                                    </Grid>
                                </div>
                            {:else if entry.id === 'windowchrome'}
                                <div style="position:relative; width:100%; height:12rem; background:var(--dlabsos-panel-bg-muted); border-radius:var(--dlabsos-radius-md); overflow:hidden">
                                    <svelte:component this={entry.component} {...v.props}>
                                        <div style="padding:1rem; font-size:0.8rem; color:var(--dlabsos-text-muted)">Body window — dimiliki pemanggil (mis. Window.svelte kernel).</div>
                                    </svelte:component>
                                </div>
                            {:else if entry.id === 'stack'}
                                <Stack direction="row" gap={2} wrap>
                                    {#each ['php-8.3', 'nginx', 'redis', 'ssl', 'octane'] as t}
                                        <Chip label={t} />
                                    {/each}
                                </Stack>
                            {:else if entry.id === 'carousel'}
                                <div style="width:22rem; max-width:100%">
                                    <Carousel slides={['Slide 1', 'Slide 2', 'Slide 3', 'Slide 4']}>
                                        <div slot="slide" let:slide style="height:8rem; display:flex; align-items:center; justify-content:center; background:var(--dlabsos-panel-bg-muted); color:var(--dlabsos-text); font-weight:600">{slide}</div>
                                    </Carousel>
                                </div>
                            {:else if entry.id === 'virtuallist'}
                                <div style="width:18rem; max-width:100%">
                                    <VirtualList items={vlistItems} height="14rem">
                                        <div slot="row" let:item style="padding:0.4rem 0.7rem; border-bottom:1px solid var(--dlabsos-divider); font-size:0.8rem">{item}</div>
                                    </VirtualList>
                                    <Muted as="div" style="margin-top:0.4rem">10.000 baris, hanya yang terlihat yang dirender.</Muted>
                                </div>
                            {:else if entry.id === 'dockpanel'}
                                <div style="width:24rem; max-width:100%">
                                    <DockPanel tabs={dockTabs} let:active>
                                        {#if active === 'explorer'}Daftar file project…
                                        {:else if active === 'output'}Log build & deploy…
                                        {:else}$ php artisan octane:reload{/if}
                                    </DockPanel>
                                </div>
                            {:else if entry.id === 'datagridvirtual'}
                                <div style="width:26rem; max-width:100%">
                                    <DataGridVirtual columns={dgvCols} rows={dgvRows} height="14rem" />
                                    <Muted as="div" style="margin-top:0.4rem">5.000 baris, sortable — hanya yang terlihat dirender.</Muted>
                                </div>
                            {:else if entry.id === 'kanban'}
                                <div style="width:100%; overflow:hidden">
                                    <Kanban bind:columns={kanbanCols} />
                                    <Muted as="div" style="margin-top:0.4rem">Seret kartu dalam & antar kolom.</Muted>
                                </div>
                            {:else if entry.id === 'floatingpanel'}
                                <div style="position:relative; width:100%; height:16rem; background:var(--dlabsos-panel-bg-muted); border-radius:var(--dlabsos-radius-md)">
                                    <FloatingPanel title="Panel mengambang" x={24} y={20} width={260} height={140}>
                                        Seret dari header untuk memindah, tarik pojok kanan-bawah untuk resize.
                                    </FloatingPanel>
                                </div>
                            {:else if entry.id === 'docklayout'}
                                <div style="width:100%; height:12rem">
                                    <DockLayout bind:zones={dockZones} let:panel>
                                        Konten panel: <strong>{panel.title}</strong> — seret tab ke zona lain.
                                    </DockLayout>
                                </div>
                            {:else if entry.id === 'brandbackdrop'}
                                <div style="position:relative; width:100%; height:12rem; border-radius:var(--dlabsos-radius-md); overflow:hidden">
                                    <svelte:component this={entry.component} {...v.props} />
                                </div>
                            {:else}
                                <svelte:component this={entry.component} {...v.props}>{v.slot ?? ''}</svelte:component>
                            {/if}
                        </div>
                    </div>
                {/each}
            </div>
        {:else}
            <div class="dk-stage">
                <Muted>Disediakan kernel — lihat backedBy untuk cara pakai.</Muted>
            </div>
        {/if}
    </section>
    {/if}

    {#if usageCode}
        <section class="dk-section">
            <SectionTitle>Cara pakai</SectionTitle>
            <div class="dk-code"><CodeBlock language={entry.layer === 'kernel' ? 'js' : 'svelte'} code={usageCode} /></div>
        </section>
    {/if}

    {#if showOverride}
        <section class="dk-section">
            <SectionTitle>Override (dari plugin/widget)</SectionTitle>
            <p class="dk-note">Ubah tampilan default dari plugin/widget-mu. Gaya komponen berada di <code>@layer dlabsos.components</code>, jadi override plugin (unlayered) menang tanpa perang spesifisitas.</p>
            <div class="dk-code"><CodeBlock language="css" code={buildOverride(entry)} /></div>
        </section>
    {/if}

    {#if entry.props?.length}
        <section class="dk-section">
            <SectionTitle>Props</SectionTitle>
            <table class="dk-props">
                <thead>
                    <tr><th>Prop</th><th>Tipe</th><th>Default</th></tr>
                </thead>
                <tbody>
                    {#each entry.props as p}
                        <tr>
                            <td><code>{p.name}</code></td>
                            <td class="dk-type">{p.type}</td>
                            <td><code>{p.default}</code></td>
                        </tr>
                    {/each}
                </tbody>
            </table>
        </section>
    {/if}
</div>

<style>
    .dk-preview {
        padding: var(--dlabsos-space-5);
        overflow-y: auto;
        height: 100%;
        box-sizing: border-box;
    }
    .dk-head-title {
        display: flex;
        align-items: center;
        gap: var(--dlabsos-space-3);
    }
    .dk-head-title h2 {
        margin: 0;
        font-size: var(--dlabsos-fs-xl);
        font-weight: 700;
        color: var(--dlabsos-text);
    }
    .dk-desc {
        margin: var(--dlabsos-space-2) 0 0;
        color: var(--dlabsos-text-muted);
        font-size: var(--dlabsos-fs-md);
        max-width: 46rem;
    }
    .dk-backed {
        display: flex;
        flex-wrap: wrap;
        gap: var(--dlabsos-space-2);
        margin-top: var(--dlabsos-space-3);
    }
    .dk-section { margin-top: var(--dlabsos-space-6); }
    .dk-note {
        margin: var(--dlabsos-space-1) 0 var(--dlabsos-space-3);
        font-size: var(--dlabsos-fs-xs);
        color: var(--dlabsos-text-muted);
    }

    /* Overview — model 3-lapis, disajikan sebagai tumpukan kaskade. */
    .dk-ov-lead { margin: 0 0 var(--dlabsos-space-5); color: var(--dlabsos-text); font-size: var(--dlabsos-fs-md); line-height: 1.55; max-width: 44rem; }

    /* Stack = <ol>; spine vertikal di gutter kiri menyambungkan ketiga lapis. */
    .dk-ov-stack {
        list-style: none;
        margin: 0;
        padding: 0 0 0 var(--dlabsos-space-4);
        max-width: 44rem;
        position: relative;
    }
    .dk-ov-stack::before {
        content: '';
        position: absolute;
        left: 3px;
        top: 0.6rem;
        bottom: 0.6rem;
        width: 2px;
        border-radius: 2px;
        background: linear-gradient(to bottom, var(--dlabsos-blue), var(--dlabsos-green) 55%, var(--dlabsos-panel-border));
        opacity: 0.5;
    }
    .dk-ov-layer {
        position: relative;
        margin-bottom: var(--dlabsos-space-3);
        padding: var(--dlabsos-space-3) var(--dlabsos-space-4);
        border: 1px solid var(--dlabsos-panel-border);
        border-left: 3px solid var(--accent, var(--dlabsos-panel-border));
        border-radius: var(--dlabsos-radius-md);
        background: var(--dlabsos-panel-bg);
        box-shadow: var(--dlabsos-shadow-sm);
        font-size: var(--dlabsos-fs-sm);
        color: var(--dlabsos-text);
    }
    /* Titik penanda di spine, sewarna aksen lapis. */
    .dk-ov-layer::before {
        content: '';
        position: absolute;
        left: calc(-1 * var(--dlabsos-space-4) - 3px);
        top: 1.1rem;
        width: 8px;
        height: 8px;
        border-radius: 50%;
        background: var(--accent, var(--dlabsos-text-muted));
        box-shadow: 0 0 0 3px var(--dlabsos-panel-bg);
    }
    .dk-ov-native { --accent: var(--dlabsos-blue); }
    .dk-ov-utility { --accent: var(--dlabsos-green); }
    .dk-ov-component { --accent: var(--dlabsos-text-muted); }

    .dk-ov-head {
        display: flex;
        align-items: center;
        gap: var(--dlabsos-space-2);
        margin-bottom: var(--dlabsos-space-2);
    }
    .dk-ov-src {
        margin-left: auto;
        font-family: var(--font-mono);
        font-size: var(--dlabsos-fs-xs);
        color: var(--dlabsos-text-muted);
    }
    .dk-ov-layer p { margin: 0 0 var(--dlabsos-space-2); line-height: 1.5; }
    .dk-ov-spec { color: var(--dlabsos-text-muted); font-size: var(--dlabsos-fs-xs); margin-bottom: 0 !important; }

    /* Baris contoh hidup di dalam kartu lapis. */
    .dk-ov-demo {
        display: flex;
        align-items: center;
        gap: var(--dlabsos-space-2);
        flex-wrap: wrap;
        margin: 0 0 var(--dlabsos-space-2);
        padding: var(--dlabsos-space-2) var(--dlabsos-space-3);
        background: var(--dlabsos-panel-bg-muted);
        border-radius: var(--dlabsos-radius-sm);
    }
    .dk-ov-demo-tag {
        font-size: 0.6rem;
        font-weight: 600;
        text-transform: uppercase;
        letter-spacing: 0.05em;
        color: var(--dlabsos-text-muted);
    }
    .dk-ov-demo :global(input) { max-width: 15rem; }

    .dk-ov-rule { margin-top: var(--dlabsos-space-5); max-width: 44rem; }
    .dk-ov-rule ul { margin: var(--dlabsos-space-2) 0; padding-left: 1.1rem; font-size: var(--dlabsos-fs-sm); color: var(--dlabsos-text); }
    .dk-ov-rule li { margin: 0.3rem 0; line-height: 1.5; }

    /* Intro halus: kartu naik + fade berurutan (hormati reduced-motion). */
    @media (prefers-reduced-motion: no-preference) {
        .dk-ov-layer { animation: dk-ov-rise 0.42s cubic-bezier(0.22, 1, 0.36, 1) both; }
        .dk-ov-native { animation-delay: 0.04s; }
        .dk-ov-utility { animation-delay: 0.12s; }
        .dk-ov-component { animation-delay: 0.2s; }
    }
    @keyframes dk-ov-rise {
        from { opacity: 0; transform: translateY(0.5rem); }
        to { opacity: 1; transform: translateY(0); }
    }

    /* Stage "HTML polos" untuk entri native. */
    .dk-native-demo { margin-bottom: var(--dlabsos-space-4); }
    .dk-native-sep { color: var(--dlabsos-text-muted); margin: 0 0.3rem; }

    /* Blok contoh kode (cara pakai / override). */
    .dk-code { max-width: 46rem; }
    .dk-variants {
        display: flex;
        flex-wrap: wrap;
        gap: var(--dlabsos-space-4);
    }
    .dk-variant {
        display: flex;
        flex-direction: column;
        gap: var(--dlabsos-space-2);
    }
    .dk-variant-label {
        font-size: var(--dlabsos-fs-xs);
        color: var(--dlabsos-text-muted);
        font-weight: 600;
    }
    .dk-stage {
        display: flex;
        align-items: center;
        gap: var(--dlabsos-space-3);
        padding: var(--dlabsos-space-4);
        background: var(--dlabsos-panel-bg-muted);
        border: 1px dashed var(--dlabsos-panel-border);
        border-radius: var(--dlabsos-radius-md);
        min-width: 12rem;
    }
    .dk-statusbar-frame {
        position: relative;
        width: 18rem;
        height: 2.6rem;
    }
    .dk-splitpane-frame {
        width: 22rem;
        height: 10rem;
        border: 1px solid var(--dlabsos-panel-border);
        border-radius: var(--dlabsos-radius-sm);
        overflow: hidden;
    }
    .dk-props { max-width: 46rem; }
    .dk-type {
        font-family: var(--font-mono);
        font-size: var(--dlabsos-fs-xs);
        color: var(--dlabsos-text-muted);
    }
</style>
