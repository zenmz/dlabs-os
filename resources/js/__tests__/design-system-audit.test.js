import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';

describe('Design System Standard & DKit Compliance', () => {
    const rootDir = process.cwd();

    it('@dlabsos/ui exports the full standard component set including new components', () => {
        const indexPath = path.join(rootDir, 'resources/js/kernel/components/ui/index.js');
        const content = fs.readFileSync(indexPath, 'utf8');

        // Form & Button Primitives
        assert.match(content, /export \{ default as Button \} from '\.\/primitives\/Button\.svelte'/);
        assert.match(content, /export \{ default as ButtonGroup \} from '\.\/primitives\/ButtonGroup\.svelte'/);
        assert.match(content, /export \{ default as PickerButton \} from '\.\/primitives\/PickerButton\.svelte'/);

        // Layout & Containers
        assert.match(content, /export \{ default as Toolbar \} from '\.\/layout\/Toolbar\.svelte'/);
        assert.match(content, /export \{ default as Tabs \} from '\.\/layout\/Tabs\.svelte'/);
        assert.match(content, /export \{ default as Card \} from '\.\/layout\/Card\.svelte'/);
        assert.match(content, /export \{ default as Split \} from '\.\/layout\/Split\.svelte'/);
        assert.match(content, /export \{ default as Sidebar \} from '\.\/layout\/Sidebar\.svelte'/);
        assert.match(content, /export \{ default as Content \} from '\.\/layout\/Content\.svelte'/);

        // Feedback & Dropdown
        assert.match(content, /export \{ default as DropdownMenu \} from '\.\/feedback\/DropdownMenu\.svelte'/);
        assert.match(content, /export \{ default as StatusDot \} from '\.\/feedback\/StatusDot\.svelte'/);
    });

    it('Tabs.svelte supports pills variant, size sm, icon, and counter badge', () => {
        const tabsPath = path.join(rootDir, 'resources/js/kernel/components/ui/layout/Tabs.svelte');
        const content = fs.readFileSync(tabsPath, 'utf8');

        assert.match(content, /export let variant = 'underline'/);
        assert.match(content, /export let size = null/);
        assert.match(content, /badge:/);
        assert.match(content, /variant-pills/);
        assert.match(content, /dlabsos-tab-badge/);
    });

    it('Tabs.svelte supports document variant with close, reorder, and tab slot', () => {
        const content = fs.readFileSync(path.join(rootDir, 'resources/js/kernel/components/ui/layout/Tabs.svelte'), 'utf8');

        assert.match(content, /'document'/);
        assert.match(content, /export let reorderable = false/);
        assert.match(content, /dispatch\('close'/);
        assert.match(content, /dispatch\('reorder'/);
        assert.match(content, /<slot name="tabActions"/);
    });

    it('barrel exports ListBox and ListItem, and both are in the DKit catalog', () => {
        const dkitLayout = path.join(rootDir, 'plugins/DKit/frontend/catalog/layout.js');
        if (!fs.existsSync(dkitLayout)) return;
        const barrel = fs.readFileSync(path.join(rootDir, 'resources/js/kernel/components/ui/index.js'), 'utf8');
        const layoutCat = fs.readFileSync(dkitLayout, 'utf8');

        assert.match(barrel, /export \{ default as ListBox \} from '\.\/layout\/ListBox\.svelte'/);
        assert.match(barrel, /export \{ default as ListItem \} from '\.\/layout\/ListItem\.svelte'/);
        assert.match(layoutCat, /id: 'listbox'/);
        assert.match(layoutCat, /id: 'listitem'/);
    });

    it('Card.svelte supports clickable and selected states with hover effect', () => {
        const cardPath = path.join(rootDir, 'resources/js/kernel/components/ui/layout/Card.svelte');
        const content = fs.readFileSync(cardPath, 'utf8');

        assert.match(content, /export let clickable = false/);
        assert.match(content, /export let selected = false/);
        assert.match(content, /is-clickable/);
        assert.match(content, /is-selected/);
    });

    it('DKit catalogs ButtonGroup, PickerButton, and DropdownMenu', () => {
        const dkitDir = path.join(rootDir, 'plugins/DKit/frontend/catalog');
        if (!fs.existsSync(dkitDir)) return;
        const formsCat = fs.readFileSync(path.join(rootDir, 'plugins/DKit/frontend/catalog/forms.js'), 'utf8');
        const feedbackCat = fs.readFileSync(path.join(rootDir, 'plugins/DKit/frontend/catalog/feedback.js'), 'utf8');
        const previewPanel = fs.readFileSync(path.join(rootDir, 'plugins/DKit/frontend/components/PreviewPanel.svelte'), 'utf8');

        assert.match(formsCat, /id: 'buttongroup'/);
        assert.match(formsCat, /id: 'pickerbutton'/);
        assert.match(feedbackCat, /id: 'dropdownmenu'/);
        assert.match(previewPanel, /Standar Spasi, Tombol &amp; Kontrol Plugin/);
    });

    it('all DKit catalog entries have unique ids across categories (prevents each_key_duplicate)', () => {
        const catDir = path.join(rootDir, 'plugins/DKit/frontend/catalog');
        if (!fs.existsSync(catDir)) return;
        const catFiles = ['overview.js', 'forms.js', 'layout.js', 'feedback.js', 'brand.js', 'kernel.js', 'roadmap.js'];
        const ids = [];
        for (const f of catFiles) {
            const src = fs.readFileSync(path.join(catDir, f), 'utf8');
            for (const m of src.matchAll(/^\s{8}id:\s*'([^']+)'/gm)) {
                ids.push(`${f}:${m[1]}`);
            }
        }
        const rawIds = ids.map((x) => x.split(':')[1]);
        const dupes = rawIds.filter((id, idx) => rawIds.indexOf(id) !== idx);
        assert.deepEqual(dupes, [], `Ditemukan duplikat id katalog DKit: ${dupes.join(', ')}`);
    });

    it('DAndroid is integrated with the standard Toolbar, Tabs, PickerButton, and DropdownMenu', () => {
        const dandroidPath = path.join(rootDir, 'plugins/DAndroid/frontend/App.svelte');
        if (!fs.existsSync(dandroidPath)) return;
        const content = fs.readFileSync(dandroidPath, 'utf8');

        // Must import the standard components
        assert.match(content, /import \{[^}]*Toolbar[^}]*\} from '@dlabsos\/ui'/);
        assert.match(content, /import \{[^}]*Tabs[^}]*\} from '@dlabsos\/ui'/);
        assert.match(content, /import \{[^}]*PickerButton[^}]*\} from '@dlabsos\/ui'/);
        assert.match(content, /import \{[^}]*DropdownMenu[^}]*\} from '@dlabsos\/ui'/);

        // The legacy custom topbar classes must be gone
        assert.doesNotMatch(content, /class="nav-tab"/);
        assert.doesNotMatch(content, /class="btn-device-switch"/);
        assert.doesNotMatch(content, /class="device-dropdown-menu"/);
    });

    it('DAndroid uses @dlabsos/ui primitives: no raw controls, hex, size sm, {@html}, or native dialogs', () => {
        const dir = path.join(rootDir, 'plugins/DAndroid/frontend');
        if (!fs.existsSync(dir) || !fs.existsSync(path.join(dir, 'components'))) return;
        const files = ['App.svelte', ...fs.readdirSync(path.join(dir, 'components')).filter((f) => f.endsWith('.svelte')).map((f) => `components/${f}`)];
        for (const rel of files) {
            const content = fs.readFileSync(path.join(dir, rel), 'utf8');
            const style = content.match(/<style>([\s\S]*?)<\/style>/)?.[1] ?? '';
            assert.doesNotMatch(content, /<(button|select|table|input)\b/, `${rel}: kontrol mentah`);
            assert.doesNotMatch(style, /#[0-9a-fA-F]{3,8}\b/, `${rel}: hex di <style>`);
            assert.doesNotMatch(style, /:global\(\.spin\)/, `${rel}: kelas global bocor`);
            assert.doesNotMatch(content, /size="(sm|xs)"/, `${rel}: size sm (dense contexts only, see 30-design-system.md)`);
            assert.doesNotMatch(content, /\{@html/, `${rel}: {@html}`);
            assert.doesNotMatch(content, /(^|[^.\w])(alert|confirm)\(/m, `${rel}: alert/confirm native`);
        }
    });

    it('SimCardBackup uses @dlabsos/ui primitives: no raw controls, hex, Tailwind colours, size sm, {@html}, native dialogs, or declarative inspector', () => {
        const dir = path.join(rootDir, 'plugins/SimCardBackup/frontend');
        if (!fs.existsSync(dir) || !fs.existsSync(path.join(dir, 'components'))) return;
        const files = ['App.svelte', ...fs.readdirSync(path.join(dir, 'components')).filter((f) => f.endsWith('.svelte')).map((f) => `components/${f}`)];
        for (const rel of files) {
            const content = fs.readFileSync(path.join(dir, rel), 'utf8');
            const style = content.match(/<style>([\s\S]*?)<\/style>/)?.[1] ?? '';
            assert.doesNotMatch(content, /<(button|select|table|input)\b/, `${rel}: raw control`);
            assert.doesNotMatch(style, /#[0-9a-fA-F]{3,8}\b/, `${rel}: hex in <style>`);
            assert.doesNotMatch(content, /class="[^"]*\b(bg|text|border|divide|ring)-(white|black|amber|red|green|blue)/, `${rel}: Tailwind colour utility`);
            assert.doesNotMatch(content, /size="(sm|xs)"/, `${rel}: size sm (ADR-127)`);
            assert.doesNotMatch(content, /\{@html/, `${rel}: {@html}`);
            assert.doesNotMatch(content, /(^|[^.\w])(alert|confirm)\(/m, `${rel}: native alert/confirm`);
            assert.doesNotMatch(content, /inspector\.open\(\{[^}]*sections/, `${rel}: declarative inspector (the kernel only reads title/width)`);
        }
    });

    // SimCard plugins are kit-only by product decision: no scoped CSS at all, layout via Stack/Grid/utility classes.
    for (const plugin of ['SimCardManager', 'SimCardBackup']) {
        it(`${plugin} uses only built-in @dlabsos/ui: no <style>, inline style, :global, raw elements, or size sm`, () => {
            const dir = path.join(rootDir, `plugins/${plugin}/frontend`);
            if (!fs.existsSync(dir) || !fs.existsSync(path.join(dir, 'components'))) return;
            const files = ['App.svelte', ...fs.readdirSync(path.join(dir, 'components')).filter((f) => f.endsWith('.svelte')).map((f) => `components/${f}`)];
            for (const rel of files) {
                const content = fs.readFileSync(path.join(dir, rel), 'utf8');
                assert.doesNotMatch(content, /<style\b/, `${rel}: <style>`);
                assert.doesNotMatch(content, /\sstyle=/, `${rel}: inline style`);
                assert.doesNotMatch(content, /:global\(/, `${rel}: :global override`);
                assert.doesNotMatch(content, /<(button|select|table|input|textarea|label|img|ul|ol|li|h[1-6])\b/, `${rel}: raw element`);
                // No utility/custom classes at all: custom plugins are gitignored in core, so Tailwind never generates their utilities.
                assert.doesNotMatch(content, /\sclass(=\{|:)/, `${rel}: dynamic class`);
                assert.doesNotMatch(content, /\sclass="(?!dlabsos-modal-(actions|error)")/, `${rel}: custom/utility class`);
                // Only the documented modal-form atoms (kernel modal API has no wrapper component for them).
                assert.doesNotMatch(content, /class="[^"]*\bdlabsos-(?!modal-actions\b|modal-error\b)/, `${rel}: raw dlabsos atom class`);
                assert.doesNotMatch(content, /size="(sm|xs)"/, `${rel}: size sm (ADR-127)`);
                assert.doesNotMatch(content, /class="[^"]*\b(bg|text|border|divide|ring)-(white|black|amber|red|green|blue|xs|sm|lg|xl|2xl)\b/, `${rel}: colour/font-size utility`);
                assert.doesNotMatch(content, /\{@html/, `${rel}: {@html}`);
                assert.doesNotMatch(content, /(^|[^.\w])(alert|confirm)\(/m, `${rel}: native alert/confirm`);
                // Svelte compiles an unimported <Component> without error; it only fails at runtime ("X is not defined").
                const script = content.match(/<script[^>]*>([\s\S]*?)<\/script>/)?.[1] ?? '';
                for (const [, tag] of content.matchAll(/<([A-Z]\w*)[\s/>]/g)) {
                    assert.match(script, new RegExp(`\\b${tag}\\b`), `${rel}: <${tag}> used but not imported`);
                }
            }
        });
    }

    it('DSpec ChartsEditorDialog and TemplateCatalogDialog use standard Tabs, Button, and Card', () => {
        const chartsPath = path.join(rootDir, 'plugins/DSpec/frontend/components/ChartsEditorDialog.svelte');
        const templatePath = path.join(rootDir, 'plugins/DSpec/frontend/components/TemplateCatalogDialog.svelte');

        const chartsContent = fs.readFileSync(chartsPath, 'utf8');
        const templateContent = fs.readFileSync(templatePath, 'utf8');

        assert.match(chartsContent, /<Tabs variant="pills"/);
        assert.doesNotMatch(chartsContent, /<button\b/);
        assert.doesNotMatch(chartsContent, /role="button"/);

        assert.match(templateContent, /<Card[^>]*clickable/);
        assert.doesNotMatch(templateContent, /<button type="button" class="dspec-tpl-card"/);
    });

    it('DNetAdmin RouterSelfCards uses standard Card and StatusDot', () => {
        const routerPath = path.join(rootDir, 'plugins/DNetAdmin/frontend/components/RouterSelfCards.svelte');
        if (!fs.existsSync(routerPath)) return;
        const content = fs.readFileSync(routerPath, 'utf8');

        assert.match(content, /<Card class="dnetadmin-fixed-card">/);
        assert.match(content, /<StatusDot/);
        assert.doesNotMatch(content, /class="dnetadmin-dot"/);
    });
    it('Button, Input, SegmentedControl, Badge, and Meter have a patch prop', () => {
        const read = (rel) => fs.readFileSync(path.join(rootDir, 'resources/js/kernel/components/ui', rel), 'utf8');
        const button = read('primitives/Button.svelte');
        assert.match(button, /export let pressed = undefined/);
        assert.match(button, /aria-pressed=/);
        assert.match(button, /export let as = 'button'/);
        assert.match(read('primitives/Input.svelte'), /export let variant = 'default'; \/\/ default \| bare/);
        assert.match(read('primitives/SegmentedControl.svelte'), /iconOnly: !!o\.iconOnly/);
        assert.match(read('feedback/Badge.svelte'), /dlabsos-badge-danger/);
        assert.match(fs.readFileSync(path.join(rootDir, 'resources/css/app.css'), 'utf8'), /\.dlabsos-badge-danger \{/);
        assert.match(read('feedback/Meter.svelte'), /export let segments = null/);
    });

    it('media & transcript components are exported and in the DKit catalog', () => {
        const barrel = fs.readFileSync(path.join(rootDir, 'resources/js/kernel/components/ui/index.js'), 'utf8');
        const catalogDir = path.join(rootDir, 'plugins/DKit/frontend/catalog');
        if (!fs.existsSync(catalogDir)) return;
        const catalog = ['forms.js', 'feedback.js']
            .map((f) => fs.readFileSync(path.join(catalogDir, f), 'utf8'))
            .join('\n');
        const components = {
            MediaPlayer: 'primitives',
            Thumbnail: 'feedback',
            MediaViewer: 'feedback',
            MessageBubble: 'feedback',
            DateSeparator: 'feedback',
            DocumentPreview: 'feedback',
        };
        for (const [name, dir] of Object.entries(components)) {
            assert.match(barrel, new RegExp(`export \\{ default as ${name} \\} from '\\./${dir}/${name}\\.svelte'`));
            assert.match(catalog, new RegExp(`id: '${name.toLowerCase()}'`));
        }
    });

    it('heavy media libraries are only loaded lazily, never imported statically', () => {
        const files = [
            'resources/js/kernel/components/ui/primitives/MediaPlayer.svelte',
            'resources/js/kernel/components/ui/feedback/MediaViewer.svelte',
            'resources/js/kernel/components/ui/feedback/DocumentPreview.svelte',
            'plugins/DAndroid/frontend/components/FilePreviewModal.svelte',
        ];
        for (const rel of files) {
            const p = path.join(rootDir, rel);
            if (!fs.existsSync(p)) continue;
            const content = fs.readFileSync(p, 'utf8');
            assert.doesNotMatch(content, /^\s*import\s+[^;]*from\s+'(plyr|viewerjs|docx-preview|xlsx|dompurify)'/m, rel);
        }
        const player = fs.readFileSync(path.join(rootDir, 'resources/js/kernel/components/ui/primitives/MediaPlayer.svelte'), 'utf8');
        assert.match(player, /iconUrl: plyrSprite/, 'sprite plyr harus dari bundle, bukan cdn.plyr.io');
    });

    it('VirtualList supports dynamic, anchor end, lanes, and reach events', () => {
        const content = fs.readFileSync(path.join(rootDir, 'resources/js/kernel/components/ui/layout/VirtualList.svelte'), 'utf8');
        assert.match(content, /export let dynamic = false/);
        assert.match(content, /export let getKey = null/);
        assert.match(content, /export let anchor = 'start'/);
        assert.match(content, /export let lanes = 1/);
        assert.match(content, /anchorTo: anchor/);
        assert.match(content, /dispatch\('reachstart'\)/);
        assert.match(content, /dispatch\('reachend'\)/);
        assert.match(content, /export (async )?function scrollToEnd/);
    });

    it('Modal control, theme, and size tokens are standardized', () => {
        const appCss = fs.readFileSync(path.join(rootDir, 'resources/css/app.css'), 'utf8');
        assert.match(appCss, /--dlabsos-control-h-sm:/);
        assert.match(appCss, /--dlabsos-control-h-md:\s*2rem;/);
        assert.match(appCss, /--dlabsos-control-h-lg:/);
        assert.match(appCss, /--dlabsos-hover-bg:/);
        assert.match(appCss, /--dlabsos-panel-border-strong:/);
        assert.match(appCss, /--dlabsos-text-dim:/);
        assert.match(appCss, /--dlabsos-text-on-accent:/);

        const read = (rel) => fs.readFileSync(path.join(rootDir, 'resources/js/kernel/components/ui', rel), 'utf8');
        assert.match(read('primitives/PickerButton.svelte'), /export let size = 'md'/);
        assert.match(read('primitives/Button.svelte'), /export let size = 'md'/);
        assert.match(read('primitives/Input.svelte'), /export let size = 'md'/);
        assert.match(read('primitives/Select.svelte'), /export let size = 'md'/);
        assert.match(read('layout/Modal.svelte'), /export let size = null/);
        assert.match(read('layout/Modal.svelte'), /\.dlabsos-modal-xl/);
    });

    it('DialogHeader, DialogContent, DialogFooter are exported from @dlabsos/ui and used by DialogHost', () => {
        const barrel = fs.readFileSync(path.join(rootDir, 'resources/js/kernel/components/ui/index.js'), 'utf8');
        const dialogHost = fs.readFileSync(path.join(rootDir, 'resources/js/kernel/desktop/DialogHost.svelte'), 'utf8');
        const appCss = fs.readFileSync(path.join(rootDir, 'resources/css/app.css'), 'utf8');

        for (const name of ['DialogHeader', 'DialogContent', 'DialogFooter']) {
            assert.match(barrel, new RegExp(`export \\{ default as ${name} \\} from '\\./layout/${name}\\.svelte'`));
            const src = fs.readFileSync(path.join(rootDir, `resources/js/kernel/components/ui/layout/${name}.svelte`), 'utf8');
            assert.match(src, /@layer dlabsos\.components/, `${name}.svelte styles live in dlabsos.components`);
        }

        const contentSrc = fs.readFileSync(path.join(rootDir, 'resources/js/kernel/components/ui/layout/DialogContent.svelte'), 'utf8');
        assert.match(contentSrc, /padding:\s*var\(--dlabsos-space-1\)\s+var\(--dlabsos-space-2\)/);
        assert.match(dialogHost, /<DialogHeader/);
        assert.match(dialogHost, /<DialogContent>/);
        assert.match(dialogHost, /<DialogFooter>/);
        assert.match(appCss, /\.dlabsos-modal-actions\s*\{[^}]*flex-shrink:\s*0;/);
    });

    it('metric primitives (Sparkline, Gauge, StatTile, WidgetCard) are exported, token-styled and in the DKit catalog', () => {
        const read = (rel) => fs.readFileSync(path.join(rootDir, rel), 'utf8');
        const barrel = read('resources/js/kernel/components/ui/index.js');
        assert.match(barrel, /export \{ default as Sparkline \} from '\.\/feedback\/Sparkline\.svelte'/);
        assert.match(barrel, /export \{ default as Gauge \} from '\.\/feedback\/Gauge\.svelte'/);
        assert.match(barrel, /export \{ default as StatTile \} from '\.\/layout\/StatTile\.svelte'/);
        assert.match(barrel, /export \{ default as WidgetCard \} from '\.\/layout\/WidgetCard\.svelte'/);

        for (const rel of ['feedback/Sparkline.svelte', 'feedback/Gauge.svelte', 'layout/StatTile.svelte', 'layout/WidgetCard.svelte']) {
            const src = read(`resources/js/kernel/components/ui/${rel}`);
            assert.match(src, /@layer dlabsos\.components/, `${rel} styles live in the components layer`);
            assert.doesNotMatch(src, /#[0-9a-fA-F]{3,8}\b/, `${rel} uses tokens, not hex colors`);
        }
        assert.match(read('resources/js/kernel/components/ui/layout/WidgetCard.svelte'), /data-window-source=\{sourceId\}/);

        // DKit is a custom package in its own repo; only check its catalog when it is cloned here.
        if (!fs.existsSync(path.join(rootDir, 'plugins/DKit/frontend/catalog'))) return;
        const feedbackCat = read('plugins/DKit/frontend/catalog/feedback.js');
        const layoutCat = read('plugins/DKit/frontend/catalog/layout.js');
        assert.match(feedbackCat, /id: 'sparkline'/);
        assert.match(feedbackCat, /id: 'gauge'/);
        assert.match(layoutCat, /id: 'stattile'/);
        assert.match(layoutCat, /id: 'widgetcard'/);
    });

    it('Chart keeps live ticks on updateSeries and deep-merges caller options', () => {
        const chart = fs.readFileSync(path.join(rootDir, 'resources/js/kernel/components/ui/feedback/Chart.svelte'), 'utf8');
        assert.match(chart, /export let timeSeries = false/);
        assert.match(chart, /export let live = false/);
        assert.match(chart, /chart\.updateSeries\(series/);
        assert.match(chart, /function deepMerge/);
        assert.match(chart, /await import\('apexcharts'\)/);
    });
});
