<!--
  DocumentPreview — pratinjau dokumen di dalam panel: Word (docx-preview), spreadsheet
  (SheetJS, tab per sheet), dan teks polos. Library dimuat lazy sesuai jenis berkas.
  `src` URL berkas (atau `data` ArrayBuffer siap pakai); `kind` docx|spreadsheet|text,
  kosong = tebak dari `filename`. Event `error` membawa pesan galat. @dlabsos/ui.
-->
<script>
    import { createEventDispatcher, tick } from 'svelte';
    import { t } from '../../../lib/i18n/index.js';
    import Spinner from './Spinner.svelte';
    import Alert from './Alert.svelte';
    import Tabs from '../layout/Tabs.svelte';

    export let src = '';
    export let data = null;
    export let kind = '';
    export let filename = '';

    const dispatch = createEventDispatcher();

    const BY_EXT = {
        docx: 'docx',
        xlsx: 'spreadsheet', xls: 'spreadsheet', csv: 'spreadsheet', ods: 'spreadsheet',
        txt: 'text', log: 'text', json: 'text', xml: 'text', md: 'text', sql: 'text', sh: 'text',
        html: 'text', css: 'text', js: 'text', yml: 'text', yaml: 'text', ini: 'text', conf: 'text',
    };

    let docxEl;
    let loading = true;
    let error = '';
    let textContent = '';
    let workbook = null;
    let XLSX = null;
    let purify = null;
    let sheets = [];
    let activeSheet = '';
    let sheetHtml = '';
    let seq = 0;

    $: resolvedKind = kind || BY_EXT[(filename.split('.').pop() || '').toLowerCase()] || 'text';
    $: load(src, data, resolvedKind);

    async function bytes() {
        if (data) return data;
        const res = await fetch(src);
        if (!res.ok) throw new Error(`HTTP ${res.status}`);
        return res.arrayBuffer();
    }

    async function load() {
        const mine = ++seq;
        loading = true;
        error = '';
        textContent = '';
        sheets = [];
        sheetHtml = '';
        if (!src && !data) {
            loading = false;
            return;
        }
        try {
            if (resolvedKind === 'docx') {
                const [buf, { renderAsync }] = await Promise.all([bytes(), import('docx-preview')]);
                if (mine !== seq) return;
                loading = false;
                await tick();
                if (mine !== seq || !docxEl) return;
                docxEl.innerHTML = '';
                await renderAsync(buf, docxEl, null, { className: 'dlabsos-docx', inWrapper: true });
                neutralizeLinks(docxEl);
            } else if (resolvedKind === 'spreadsheet') {
                const [buf, mod, { default: DOMPurify }] = await Promise.all([bytes(), import('xlsx'), import('dompurify')]);
                if (mine !== seq) return;
                XLSX = mod;
                purify = DOMPurify;
                workbook = XLSX.read(buf, { type: 'array' });
                sheets = workbook.SheetNames.map((name) => ({ value: name, label: name }));
                selectSheet(sheets[0]?.value ?? '');
                loading = false;
            } else {
                const buf = await bytes();
                if (mine !== seq) return;
                textContent = new TextDecoder().decode(buf);
                loading = false;
            }
        } catch (e) {
            if (mine !== seq) return;
            error = e?.message || String(e);
            loading = false;
            dispatch('error', { message: error });
        }
    }

    function neutralizeLinks(root) {
        for (const a of root.querySelectorAll('a[href]')) {
            const href = a.getAttribute('href').trim();
            if (/^(https?:|mailto:|#)/i.test(href)) {
                if (!href.startsWith('#')) {
                    a.target = '_blank';
                    a.rel = 'noopener noreferrer';
                }
            } else {
                a.removeAttribute('href');
            }
        }
    }

    function selectSheet(name) {
        activeSheet = name;
        const sheet = workbook?.Sheets?.[name];
        sheetHtml = sheet ? purify.sanitize(XLSX.utils.sheet_to_html(sheet, { header: '', footer: '' })) : '';
    }
</script>

<div class="dlabsos-docpreview">
    {#if loading}
        <div class="dlabsos-docpreview-state"><Spinner size={18} /> {$t('media.loading')}</div>
    {:else if error}
        <div class="dlabsos-docpreview-state"><Alert variant="danger" title={$t('media.loadFailed')}>{error}</Alert></div>
    {:else if resolvedKind === 'docx'}
        <div class="dlabsos-docpreview-docx" bind:this={docxEl}></div>
    {:else if resolvedKind === 'spreadsheet'}
        {#if sheets.length > 1}
            <div class="dlabsos-docpreview-sheets">
                <Tabs variant="pills" tabs={sheets} active={activeSheet} on:change={(e) => selectSheet(e.detail)} />
            </div>
        {/if}
        <div class="dlabsos-docpreview-sheet">{@html sheetHtml}</div>
    {:else}
        <pre class="dlabsos-docpreview-text">{textContent}</pre>
    {/if}
</div>

<style>
    @layer dlabsos.components {
    .dlabsos-docpreview {
        display: flex;
        flex-direction: column;
        width: 100%;
        height: 100%;
        min-height: 0;
        background: var(--dlabsos-panel-bg);
        color: var(--dlabsos-text);
    }
    .dlabsos-docpreview-state {
        display: flex;
        align-items: center;
        justify-content: center;
        gap: var(--dlabsos-space-2);
        flex: 1;
        padding: var(--dlabsos-space-4);
        color: var(--dlabsos-text-muted);
        font-size: var(--dlabsos-fs-sm);
    }
    .dlabsos-docpreview-docx { flex: 1; overflow: auto; }
    .dlabsos-docpreview-docx :global(.dlabsos-docx-wrapper) {
        background: var(--dlabsos-panel-bg-muted);
        padding: var(--dlabsos-space-4);
    }
    .dlabsos-docpreview-docx :global(.dlabsos-docx) { box-shadow: var(--dlabsos-shadow-md); }
    .dlabsos-docpreview-sheets {
        padding: var(--dlabsos-space-2) var(--dlabsos-space-3);
        border-bottom: 1px solid var(--dlabsos-divider);
    }
    .dlabsos-docpreview-sheet { flex: 1; overflow: auto; }
    .dlabsos-docpreview-sheet :global(table) {
        border-collapse: collapse;
        font-size: var(--dlabsos-fs-xs);
    }
    .dlabsos-docpreview-sheet :global(td),
    .dlabsos-docpreview-sheet :global(th) {
        border: 1px solid var(--dlabsos-divider);
        padding: 0.25rem var(--dlabsos-space-2);
        white-space: nowrap;
    }
    .dlabsos-docpreview-sheet :global(tr:first-child td) {
        position: sticky;
        top: 0;
        background: var(--dlabsos-panel-bg-muted-solid);
        font-weight: var(--dlabsos-fw-semibold);
    }
    .dlabsos-docpreview-text {
        flex: 1;
        margin: 0;
        overflow: auto;
        padding: var(--dlabsos-space-4);
        font-family: var(--font-mono);
        font-size: var(--dlabsos-fs-xs);
        line-height: 1.55;
        white-space: pre-wrap;
        overflow-wrap: anywhere;
    }
    }
</style>
