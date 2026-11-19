<script>
    // DocumentDialog — popup preview dokumen di percakapan (PDF, Word, spreadsheet, teks).
    // Dirender via ctx.ui.dialog({ chrome:false }); tombol unduh tetap tersedia.
    import { onDestroy } from 'svelte';
    import { Alert, DocumentPreview, Icon, Spinner } from '@dlabsos/ui';
    import { fmtSize } from '../lib/media.js';

    export let t;
    export let src;
    export let name = '';
    export let size = null;
    export let kind;
    export let close = () => {};

    let data = null;
    let pdfUrl = '';
    let error = '';
    let loading = true;

    async function load() {
        try {
            const res = await fetch(src);
            if (!res.ok) throw new Error(`HTTP ${res.status}`);
            const bytes = await res.arrayBuffer();
            // The stored MIME is chosen by the sender; forcing PDF keeps a disguised HTML file inert.
            if (kind === 'pdf') pdfUrl = URL.createObjectURL(new Blob([bytes], { type: 'application/pdf' }));
            else data = bytes;
        } catch (e) {
            error = e?.message || '';
        } finally {
            loading = false;
        }
    }
    load();

    onDestroy(() => { if (pdfUrl) URL.revokeObjectURL(pdfUrl); });
</script>

<div class="dlabsos-dialog-frame dd-frame">
    <div class="dd-head">
        <Icon name="file" size={16} />
        <span class="dd-title" title={name}>{name}</span>
        {#if size}<span class="dd-size">{fmtSize(size)}</span>{/if}
        <a class="dd-icon-btn" href={src} download={name} title={$t('doc.download')} aria-label={$t('doc.download')}>
            <Icon name="download" size={16} />
        </a>
        <button class="dd-icon-btn" type="button" title={$t('doc.close')} aria-label={$t('doc.close')} on:click={() => close()}>
            <Icon name="x" size={16} />
        </button>
    </div>
    <div class="dd-body">
        {#if loading}
            <div class="dd-center"><Spinner /></div>
        {:else if error}
            <Alert variant="danger">{$t('doc.failed', { error })}</Alert>
        {:else if pdfUrl}
            <iframe class="dd-pdf" src={pdfUrl} title={name}></iframe>
        {:else}
            <DocumentPreview {data} {kind} filename={name} />
        {/if}
    </div>
</div>

<style>
    @layer dlabsos.components {
        .dd-frame {
            width: min(60rem, calc(100vw - 2rem)); height: min(80vh, 48rem);
            display: flex; flex-direction: column; gap: var(--dlabsos-space-2); padding: var(--dlabsos-space-3);
        }
        .dd-head { display: flex; align-items: center; gap: var(--dlabsos-space-2); min-width: 0; }
        .dd-title { font-weight: 700; flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
        .dd-size { color: var(--dlabsos-text-muted); font-size: 0.8rem; }
        .dd-icon-btn {
            border: none; background: transparent; color: var(--dlabsos-text-muted); cursor: pointer;
            display: grid; place-items: center; padding: 0.25rem; border-radius: var(--dlabsos-radius-full);
        }
        .dd-icon-btn:hover { background: var(--dlabsos-surface-soft); color: var(--dlabsos-text); }
        .dd-body { flex: 1; min-height: 0; overflow: auto; }
        .dd-center { height: 100%; display: grid; place-items: center; }
        .dd-pdf { width: 100%; height: 100%; border: none; border-radius: var(--dlabsos-radius-md); }
    }
</style>
