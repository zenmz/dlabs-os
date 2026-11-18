<!--
  CodeBlock — blok kode monospace dengan label bahasa + tombol salin. Membungkus
  atom .dlabsos-codeblock*. Tanpa syntax-highlight (hindari dependency berat) —
  fokus keterbacaan + copy. `code` teks; `language` label. @dlabsos/ui.
-->
<script>
    import Copy from '@lucide/svelte/icons/copy';
    import Check from '@lucide/svelte/icons/check';
    import Button from '../primitives/Button.svelte';
    import { t } from '../../../lib/i18n/index.js';

    export let code = '';
    export let language = '';

    let copied = false;
    async function copy() {
        try {
            await navigator.clipboard.writeText(code);
            copied = true;
            setTimeout(() => (copied = false), 1500);
        } catch {
            /* clipboard tak tersedia — abaikan */
        }
    }
</script>

<div class="dlabsos-codeblock">
    <div class="dlabsos-codeblock-bar">
        <span>{language || 'teks'}</span>
        <Button variant="ghost" iconOnly size="sm" type="button" aria-label={$t('ui.codeBlock.copy')} on:click={copy}>
            {#if copied}<Check size={13} strokeWidth={2} />{:else}<Copy size={13} strokeWidth={2} />{/if}
        </Button>
    </div>
    <pre>{code}</pre>
</div>

<style>
    @layer dlabsos.components {
    /* CodeBlock. */
    .dlabsos-codeblock {
        position: relative;
        background: var(--dlabsos-panel-bg-muted);
        border: 1px solid var(--dlabsos-panel-border);
        border-radius: var(--dlabsos-radius-md);
        overflow: hidden;
        font-family: var(--font-mono);
        font-size: var(--dlabsos-fs-xs);
    }
    .dlabsos-codeblock-bar {
        display: flex;
        align-items: center;
        justify-content: space-between;
        padding: var(--dlabsos-space-1) var(--dlabsos-space-3);
        background: var(--dlabsos-panel-bg);
        border-bottom: 1px solid var(--dlabsos-divider);
        color: var(--dlabsos-text-muted);
    }
    .dlabsos-codeblock pre { margin: 0; padding: var(--dlabsos-space-3); overflow-x: auto; color: var(--dlabsos-text); }
    }
</style>
