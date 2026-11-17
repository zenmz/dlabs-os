import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';

describe('Design System Standard & DKit Compliance', () => {
    const rootDir = process.cwd();

    it('@dlabsos/ui mengekspor komponen standar lengkap termasuk komponen baru', () => {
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

    it('Tabs.svelte mendukung variant pills, size sm, icon, dan counter badge', () => {
        const tabsPath = path.join(rootDir, 'resources/js/kernel/components/ui/layout/Tabs.svelte');
        const content = fs.readFileSync(tabsPath, 'utf8');

        assert.match(content, /export let variant = 'underline'/);
        assert.match(content, /export let size = null/);
        assert.match(content, /badge:/);
        assert.match(content, /variant-pills/);
        assert.match(content, /dlabsos-tab-badge/);
    });

    it('Card.svelte mendukung clickable dan selected states dengan hover effect', () => {
        const cardPath = path.join(rootDir, 'resources/js/kernel/components/ui/layout/Card.svelte');
        const content = fs.readFileSync(cardPath, 'utf8');

        assert.match(content, /export let clickable = false/);
        assert.match(content, /export let selected = false/);
        assert.match(content, /is-clickable/);
        assert.match(content, /is-selected/);
    });

    it('DKit mengkatalogkan ButtonGroup, PickerButton, dan DropdownMenu', () => {
        const formsCat = fs.readFileSync(path.join(rootDir, 'plugins/DKit/frontend/catalog/forms.js'), 'utf8');
        const feedbackCat = fs.readFileSync(path.join(rootDir, 'plugins/DKit/frontend/catalog/feedback.js'), 'utf8');
        const previewPanel = fs.readFileSync(path.join(rootDir, 'plugins/DKit/frontend/components/PreviewPanel.svelte'), 'utf8');

        assert.match(formsCat, /id: 'buttongroup'/);
        assert.match(formsCat, /id: 'pickerbutton'/);
        assert.match(feedbackCat, /id: 'dropdownmenu'/);
        assert.match(previewPanel, /Standar Spasi, Tombol &amp; Kontrol Plugin/);
    });

    it('DAndroid telah terintegrasi dengan Toolbar, Tabs, PickerButton, dan DropdownMenu standar', () => {
        const dandroidPath = path.join(rootDir, 'plugins/DAndroid/frontend/App.svelte');
        const content = fs.readFileSync(dandroidPath, 'utf8');

        // Harus mengimpor komponen standar
        assert.match(content, /import \{[^}]*Toolbar[^}]*\} from '@dlabsos\/ui'/);
        assert.match(content, /import \{[^}]*Tabs[^}]*\} from '@dlabsos\/ui'/);
        assert.match(content, /import \{[^}]*PickerButton[^}]*\} from '@dlabsos\/ui'/);
        assert.match(content, /import \{[^}]*DropdownMenu[^}]*\} from '@dlabsos\/ui'/);

        // Tidak boleh lagi ada kelas custom topbar kuno
        assert.doesNotMatch(content, /class="nav-tab"/);
        assert.doesNotMatch(content, /class="btn-device-switch"/);
        assert.doesNotMatch(content, /class="device-dropdown-menu"/);
    });

    it('DSpec ChartsEditorDialog dan TemplateCatalogDialog menggunakan Tabs, Button standar, dan Card', () => {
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

    it('DNetAdmin RouterSelfCards menggunakan Card dan StatusDot standar', () => {
        const routerPath = path.join(rootDir, 'plugins/DNetAdmin/frontend/components/RouterSelfCards.svelte');
        const content = fs.readFileSync(routerPath, 'utf8');

        assert.match(content, /<Card class="dnetadmin-fixed-card">/);
        assert.match(content, /<StatusDot/);
        assert.doesNotMatch(content, /class="dnetadmin-dot"/);
    });
    it('Button, Input, SegmentedControl, Badge, dan Meter punya prop tambalan', () => {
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
});
