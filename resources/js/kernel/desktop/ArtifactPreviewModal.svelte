<script>
    import { t } from '@dlabsos/i18n';
    import { workflowState } from './workflowStore.js';

    export let preview;

    function handleClose() {
        workflowState.closePreview();
    }

    function getIcon(p) {
        if (p.is_image) return '🖼️';
        if (p.is_diff) return '🔀';
        if (p.is_markdown) return '📄';
        if (p.is_json) return '⚡';
        return '📜';
    }

    function formatDiffLine(line) {
        if (line.startsWith('+') && !line.startsWith('+++')) {
            return { type: 'add', text: line };
        }
        if (line.startsWith('-') && !line.startsWith('---')) {
            return { type: 'del', text: line };
        }
        if (line.startsWith('@@')) {
            return { type: 'hunk', text: line };
        }
        return { type: 'context', text: line };
    }

    $: diffLines = preview?.is_diff && preview?.content
        ? preview.content.split('\n').map(formatDiffLine)
        : [];
</script>

{#if preview}
    <div class="preview-backdrop" on:click|self={handleClose}>
        <div class="preview-modal">
            <div class="preview-header">
                <div class="header-left">
                    <span class="file-icon">{getIcon(preview)}</span>
                    <div class="file-info">
                        <h4>{preview.name}</h4>
                        <div class="meta-row">
                            <span class="meta-pill">{preview.formatted_size}</span>
                            <span class="meta-pill">{preview.mime_type}</span>
                            <span class="meta-pill">Oleh: {preview.creator_name}</span>
                        </div>
                    </div>
                </div>
                <div class="header-actions">
                    <a
                        href="/api/workspace/artifacts/{preview.uuid}/download"
                        class="btn-download"
                        download={preview.name}
                        title={$t('desktop.artifact.downloadTitle')}
                    >
                        ⬇️ {$t('desktop.artifact.download')}
                    </a>
                    <button class="btn-close" on:click={handleClose}>✕</button>
                </div>
            </div>

            <div class="preview-body">
                {#if preview.is_image}
                    <div class="image-wrapper">
                        <img src="/api/workspace/artifacts/{preview.uuid}/download" alt={preview.name} />
                    </div>
                {:else if preview.is_diff}
                    <div class="diff-viewer">
                        {#each diffLines as line}
                            <div class="diff-line line-{line.type}">
                                <pre>{line.text}</pre>
                            </div>
                        {/each}
                    </div>
                {:else if preview.is_json}
                    <pre class="code-viewer json-viewer">{preview.content}</pre>
                {:else}
                    <pre class="code-viewer">{preview.content}</pre>
                {/if}

                {#if preview.truncated}
                    <div class="truncated-banner">
                        ⚠️ {$t('workflow.preview.truncated', { count: preview.total_chars })}
                    </div>
                {/if}
            </div>

            <div class="preview-footer">
                <button class="btn-secondary" on:click={handleClose}>{$t('workflow.preview.close')}</button>
            </div>
        </div>
    </div>
{/if}

<style>
    .preview-backdrop {
        position: fixed;
        inset: 0;
        background: rgba(0, 0, 0, 0.75);
        backdrop-filter: blur(6px);
        display: flex;
        align-items: center;
        justify-content: center;
        z-index: 10001;
    }

    .preview-modal {
        background: #090d16;
        border: 1px solid rgba(255, 255, 255, 0.18);
        border-radius: 12px;
        width: 90%;
        max-width: 760px;
        max-height: 85vh;
        display: flex;
        flex-direction: column;
        box-shadow: 0 25px 35px -5px rgba(0, 0, 0, 0.6);
        color: #f1f5f9;
        overflow: hidden;
    }

    .preview-header {
        display: flex;
        justify-content: space-between;
        align-items: center;
        padding: 0.875rem 1.25rem;
        background: rgba(255, 255, 255, 0.03);
        border-bottom: 1px solid rgba(255, 255, 255, 0.08);
    }

    .header-left {
        display: flex;
        align-items: center;
        gap: 0.75rem;
    }

    .file-icon {
        font-size: 1.5rem;
    }

    .file-info h4 {
        margin: 0;
        font-size: 1rem;
        font-weight: 600;
        color: #e2e8f0;
    }

    .meta-row {
        display: flex;
        gap: 0.375rem;
        margin-top: 0.25rem;
    }

    .meta-pill {
        font-size: 0.6875rem;
        padding: 0.125rem 0.375rem;
        background: rgba(255, 255, 255, 0.08);
        border-radius: 4px;
        color: #94a3b8;
    }

    .header-actions {
        display: flex;
        align-items: center;
        gap: 0.5rem;
    }

    .btn-download {
        display: inline-flex;
        align-items: center;
        gap: 0.25rem;
        padding: 0.3125rem 0.625rem;
        background: rgba(56, 189, 248, 0.15);
        border: 1px solid rgba(56, 189, 248, 0.4);
        border-radius: 6px;
        color: #38bdf8;
        font-size: 0.75rem;
        text-decoration: none;
        font-weight: 600;
        cursor: pointer;
    }

    .btn-download:hover {
        background: rgba(56, 189, 248, 0.25);
    }

    .btn-close {
        background: none;
        border: none;
        color: rgba(255, 255, 255, 0.5);
        cursor: pointer;
        font-size: 1.125rem;
        padding: 0.25rem;
    }

    .preview-body {
        padding: 1rem 1.25rem;
        overflow-y: auto;
        flex: 1;
        font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace;
        font-size: 0.8125rem;
        background: #050811;
    }

    .code-viewer {
        margin: 0;
        white-space: pre-wrap;
        word-break: break-all;
        line-height: 1.5;
        color: #cbd5e1;
    }

    .json-viewer {
        color: #38bdf8;
    }

    .diff-viewer {
        display: flex;
        flex-direction: column;
    }

    .diff-line {
        padding: 0.125rem 0.375rem;
        border-radius: 2px;
    }

    .diff-line pre {
        margin: 0;
        font-family: inherit;
        white-space: pre-wrap;
    }

    .line-add {
        background: rgba(52, 211, 153, 0.15);
        color: #34d399;
    }

    .line-del {
        background: rgba(248, 113, 113, 0.15);
        color: #f87171;
    }

    .line-hunk {
        background: rgba(147, 197, 253, 0.1);
        color: #60a5fa;
        font-weight: 600;
    }

    .line-context {
        color: #94a3b8;
    }

    .image-wrapper {
        display: flex;
        justify-content: center;
        align-items: center;
        padding: 1rem;
    }

    .image-wrapper img {
        max-width: 100%;
        max-height: 50vh;
        border-radius: 6px;
        box-shadow: 0 4px 6px -1px rgba(0, 0, 0, 0.3);
    }

    .truncated-banner {
        margin-top: 1rem;
        padding: 0.5rem 0.75rem;
        background: rgba(251, 191, 36, 0.15);
        border: 1px solid rgba(251, 191, 36, 0.3);
        border-radius: 6px;
        color: #fbbf24;
        font-size: 0.75rem;
        font-family: sans-serif;
    }

    .preview-footer {
        padding: 0.75rem 1.25rem;
        background: rgba(255, 255, 255, 0.02);
        border-top: 1px solid rgba(255, 255, 255, 0.08);
        display: flex;
        justify-content: flex-end;
    }

    .btn-secondary {
        background: rgba(255, 255, 255, 0.08);
        border: 1px solid rgba(255, 255, 255, 0.15);
        color: #cbd5e1;
        padding: 0.375rem 0.75rem;
        border-radius: 6px;
        font-size: 0.8125rem;
        cursor: pointer;
    }
</style>
