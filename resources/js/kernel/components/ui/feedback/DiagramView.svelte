<!--
  DiagramView — diagram Mermaid/DBML jadi SVG tersaring (lewat renderDiagramSvg di
  kernel/lib/diagram.js; mermaid & @dbml/parse dimuat lazy). `kind`: mermaid | dbml.
  DBML menampilkan tabel detail untuk note/index/enum/default di bawah ERD. Galat
  parser tampil per baris. Re-render saat tema desktop berganti. @dlabsos/ui.
-->
<script>
    import { onMount, onDestroy } from 'svelte';
    import { renderDiagramSvg } from '../../../lib/diagram.js';
    import { t, fmt } from '../../../lib/i18n/index.js';
    import Spinner from './Spinner.svelte';
    import Alert from './Alert.svelte';
    import SectionTitle from './SectionTitle.svelte';

    export let kind = 'mermaid'; // mermaid | dbml
    export let source = '';
    export let id = '';

    let svg = '';
    let details = null;
    let error = null;
    let loading = true;
    let ready = false;
    let ticket = 0;
    let timer;
    let observer;

    async function run() {
        const mine = ++ticket;
        loading = true;
        const result = await renderDiagramSvg({ kind, source, id: id || undefined });
        if (mine !== ticket) return;
        loading = false;
        if (result.error) {
            error = result.error;
            return;
        }
        error = null;
        svg = result.svg;
        details = result.details ?? null;
    }

    // Debounce supaya pratinjau editor tak mengantre satu render per ketukan.
    function schedule() {
        clearTimeout(timer);
        timer = setTimeout(run, svg ? 150 : 0);
    }

    onMount(() => {
        ready = true;
        observer = new MutationObserver(schedule);
        observer.observe(document.body, { attributes: true, attributeFilter: ['data-theme'] });
    });
    onDestroy(() => {
        ticket++;
        clearTimeout(timer);
        observer?.disconnect();
    });

    $: if (ready) { kind; source; id; schedule(); }

    $: errorTitle = !error
        ? ''
        : error.code === 'too_large'
          ? $t('diagram.error.tooLarge', { limit: $fmt.number(error.limit) })
          : error.code === 'load_failed'
            ? $t('diagram.error.loadFailed')
            : error.code === 'external_image'
              ? $t('diagram.error.externalImage')
              : error.code === 'unknown_kind'
              ? $t('diagram.error.unknownKind', { kind: error.kind })
              : error.line && error.column
                ? $t('diagram.error.atLineColumn', { line: error.line, column: error.column })
                : error.line
                  ? $t('diagram.error.atLine', { line: error.line })
                : $t('diagram.error.title');

    $: flags = (c) =>
        [c.notNull && $t('diagram.flag.notNull'), c.increment && $t('diagram.flag.increment')].filter(Boolean).join(', ');
    $: indexKind = (i) => [i.pk && 'PK', i.unique && $t('diagram.flag.unique'), i.type].filter(Boolean).join(', ');
</script>

<div class="dlabsos-diagram" aria-busy={loading}>
    {#if error}
        <Alert variant="danger" title={errorTitle}>
            {#if !error.code}<pre class="dlabsos-diagram-error">{error.message}</pre>{/if}
        </Alert>
    {/if}

    {#if svg}
        <div class="dlabsos-diagram-svg" class:is-stale={loading || error}>{@html svg}</div>
    {:else if loading}
        <div class="dlabsos-diagram-loading"><Spinner size={16} /></div>
    {/if}

    {#if details && !error}
        {#if details.tables.length}
            <SectionTitle>{$t('diagram.details.tables')}</SectionTitle>
            <table>
                <thead><tr><th>{$t('diagram.col.table')}</th><th>{$t('diagram.col.note')}</th></tr></thead>
                <tbody>
                    {#each details.tables as row}<tr><td><code>{row.name}</code></td><td>{row.note}</td></tr>{/each}
                </tbody>
            </table>
        {/if}
        {#if details.columns.length}
            <SectionTitle>{$t('diagram.details.columns')}</SectionTitle>
            <table>
                <thead>
                    <tr>
                        <th>{$t('diagram.col.column')}</th><th>{$t('diagram.col.type')}</th><th>{$t('diagram.col.default')}</th>
                        <th>{$t('diagram.col.constraint')}</th><th>{$t('diagram.col.note')}</th>
                    </tr>
                </thead>
                <tbody>
                    {#each details.columns as row}
                        <tr>
                            <td>
                                <code>{row.table}.{row.column}</code>
                                {#if row.shownAs}<span class="dlabsos-diagram-muted">{$t('diagram.shownAs', { name: row.shownAs })}</span>{/if}
                            </td>
                            <td><code>{row.type}</code></td>
                            <td>{#if row.default !== null}<code>{row.default}</code>{/if}</td>
                            <td>{flags(row)}</td><td>{row.note ?? ''}</td>
                        </tr>
                    {/each}
                </tbody>
            </table>
        {/if}
        {#if details.indexes.length}
            <SectionTitle>{$t('diagram.details.indexes')}</SectionTitle>
            <table>
                <thead>
                    <tr>
                        <th>{$t('diagram.col.table')}</th><th>{$t('diagram.col.name')}</th><th>{$t('diagram.col.columns')}</th>
                        <th>{$t('diagram.col.kind')}</th><th>{$t('diagram.col.note')}</th>
                    </tr>
                </thead>
                <tbody>
                    {#each details.indexes as row}
                        <tr>
                            <td><code>{row.table}</code></td><td>{row.name ?? ''}</td><td><code>{row.columns.join(', ')}</code></td>
                            <td>{indexKind(row)}</td><td>{row.note ?? ''}</td>
                        </tr>
                    {/each}
                </tbody>
            </table>
        {/if}
        {#if details.enums.length}
            <SectionTitle>{$t('diagram.details.enums')}</SectionTitle>
            <table>
                <thead><tr><th>{$t('diagram.col.name')}</th><th>{$t('diagram.col.values')}</th><th>{$t('diagram.col.note')}</th></tr></thead>
                <tbody>
                    {#each details.enums as row}
                        <tr>
                            <td><code>{row.name}</code></td>
                            <td>{#each row.values as v, i}{i ? ', ' : ''}<code>{v.name}</code>{v.note ? ` (${v.note})` : ''}{/each}</td>
                            <td>{row.note ?? ''}</td>
                        </tr>
                    {/each}
                </tbody>
            </table>
        {/if}
        {#if details.notes.length}
            <SectionTitle>{$t('diagram.details.notes')}</SectionTitle>
            <table>
                <thead><tr><th>{$t('diagram.col.name')}</th><th>{$t('diagram.col.note')}</th></tr></thead>
                <tbody>
                    {#each details.notes as row}<tr><td>{row.name ?? ''}</td><td>{row.text}</td></tr>{/each}
                </tbody>
            </table>
        {/if}
    {/if}
</div>

<style>
    @layer dlabsos.components {
    .dlabsos-diagram { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); min-width: 0; }
    .dlabsos-diagram-svg { overflow-x: auto; }
    .dlabsos-diagram-svg :global(svg) { max-width: 100%; height: auto; }
    .dlabsos-diagram-svg.is-stale { opacity: 0.5; }
    .dlabsos-diagram-loading { display: flex; justify-content: center; padding: var(--dlabsos-space-5); }
    .dlabsos-diagram-error { margin: 0; white-space: pre-wrap; font-family: var(--font-mono); font-size: var(--dlabsos-fs-xs); }
    .dlabsos-diagram-muted { display: block; color: var(--dlabsos-text-muted); font-size: var(--dlabsos-fs-xs); }
    }
</style>
