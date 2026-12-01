<!-- CodeEditor: syntax-highlighting code editor on CodeMirror 6, themed with --dlabsos-* tokens. `language`: php|javascript|typescript|json|yaml|markdown|mermaid|dbml (else plain); bind:value, readonly, diagnostics, completions, extensions, revealLine/insertText/getSelection via bind:this. For light display-only use <CodeBlock>. -->
<script context="module">
    const ALIASES = { js: 'javascript', ts: 'typescript', yml: 'yaml', md: 'markdown', mmd: 'mermaid' };
    // Languages using --dlabsos-* token highlighting; older ones keep the CodeMirror default style.
    const TOKEN_STYLED = new Set(['markdown', 'mermaid', 'dbml']);

    const normalize = (l) => {
        const key = String(l ?? '').trim().toLowerCase();
        return ALIASES[key] ?? key;
    };

    // Module-level cache: LanguageSupport is immutable, so editors share it and each language pack loads once.
    const cache = new Map();
    const once = (key, load) => {
        if (!cache.has(key)) cache.set(key, load().catch((e) => { cache.delete(key); throw e; }));
        return cache.get(key);
    };

    const pureLib = () => once('lib', () => import('../../../lib/codeEditor.js'));

    const streamSupport = (parserKey) =>
        once(parserKey, async () => {
            const [{ StreamLanguage, LanguageSupport }, lib] = await Promise.all([import('@codemirror/language'), pureLib()]);
            return new LanguageSupport(StreamLanguage.define(lib[parserKey]));
        });

    const SUPPORT = {
        php: () => once('php', () => import('@codemirror/lang-php').then((m) => m.php())),
        javascript: () => once('javascript', () => import('@codemirror/lang-javascript').then((m) => m.javascript())),
        typescript: () => once('typescript', () => import('@codemirror/lang-javascript').then((m) => m.javascript({ typescript: true }))),
        json: () => once('json', () => import('@codemirror/lang-json').then((m) => m.json())),
        yaml: () => once('yaml', () => import('@codemirror/lang-yaml').then((m) => m.yaml())),
        mermaid: () => streamSupport('mermaidStreamParser'),
        dbml: () => streamSupport('dbmlStreamParser'),
        markdown: () =>
            once('markdown', async () => {
                const [{ markdown }, { LanguageDescription }] = await Promise.all([import('@codemirror/lang-markdown'), import('@codemirror/language')]);
                const fence = (name, alias, load) => LanguageDescription.of({ name, alias, load });
                return markdown({
                    codeLanguages: [
                        fence('mermaid', ['mmd'], SUPPORT.mermaid),
                        fence('dbml', [], SUPPORT.dbml),
                        fence('javascript', ['js', 'mjs', 'cjs'], SUPPORT.javascript),
                        fence('json', [], SUPPORT.json),
                        fence('yaml', ['yml'], SUPPORT.yaml),
                        fence('php', [], SUPPORT.php),
                    ],
                });
            }),
    };

    const tokenHighlight = () =>
        once('highlight', async () => {
            const [{ HighlightStyle, syntaxHighlighting }, { tags }] = await Promise.all([import('@codemirror/language'), import('@lezer/highlight')]);
            return syntaxHighlighting(
                HighlightStyle.define([
                    { tag: [tags.keyword, tags.controlKeyword, tags.definitionKeyword, tags.moduleKeyword, tags.operatorKeyword], color: 'var(--dlabsos-blue)' },
                    { tag: [tags.string, tags.special(tags.string), tags.regexp], color: 'var(--dlabsos-green)' },
                    { tag: [tags.comment, tags.lineComment, tags.blockComment], color: 'var(--dlabsos-text-muted)', fontStyle: 'italic' },
                    { tag: [tags.number, tags.bool, tags.atom, tags.null], color: 'var(--dlabsos-warn)' },
                    { tag: [tags.typeName, tags.className], color: 'color-mix(in srgb, var(--dlabsos-blue) 60%, var(--dlabsos-text))' },
                    { tag: [tags.operator, tags.bracket, tags.punctuation, tags.meta, tags.processingInstruction], color: 'var(--dlabsos-text-muted)' },
                    { tag: tags.invalid, color: 'var(--dlabsos-danger)' },
                    { tag: tags.heading1, fontSize: '1.3em', fontWeight: '700' },
                    { tag: tags.heading2, fontSize: '1.15em', fontWeight: '700' },
                    { tag: [tags.heading3, tags.heading4, tags.heading5, tags.heading6], fontWeight: '650' },
                    { tag: tags.strong, fontWeight: '700' },
                    { tag: tags.emphasis, fontStyle: 'italic' },
                    { tag: tags.strikethrough, textDecoration: 'line-through' },
                    { tag: [tags.link, tags.url], color: 'var(--dlabsos-blue)' },
                    { tag: tags.monospace, fontFamily: 'var(--font-mono)' },
                    { tag: tags.quote, color: 'var(--dlabsos-text-muted)', fontStyle: 'italic' },
                ]),
            );
        });

    // VS Code "Modern" palette for code languages; the colours are variables a package sets, with the kernel's as fallback.
    const vscodeHighlight = () =>
        once('vscode', async () => {
            const [{ HighlightStyle, syntaxHighlighting }, { tags }] = await Promise.all([import('@codemirror/language'), import('@lezer/highlight')]);
            const c = (name) => `var(--dc-syn-${name}, var(--dlabsos-text))`;
            return syntaxHighlighting(
                HighlightStyle.define([
                    { tag: [tags.keyword, tags.definitionKeyword, tags.modifier, tags.operatorKeyword, tags.self, tags.bool, tags.null, tags.atom], color: c('keyword') },
                    { tag: [tags.controlKeyword, tags.moduleKeyword], color: c('control') },
                    { tag: [tags.string, tags.special(tags.string), tags.character, tags.docString], color: c('string') },
                    { tag: [tags.regexp], color: c('regexp') },
                    { tag: [tags.escape], color: c('escape') },
                    { tag: [tags.comment, tags.lineComment, tags.blockComment, tags.docComment], color: c('comment') },
                    { tag: [tags.number, tags.integer, tags.float], color: c('number') },
                    { tag: [tags.function(tags.variableName), tags.function(tags.propertyName)], color: c('function') },
                    { tag: [tags.variableName, tags.propertyName, tags.attributeName, tags.labelName], color: c('variable') },
                    { tag: [tags.typeName, tags.className, tags.namespace], color: c('type') },
                    { tag: [tags.tagName, tags.processingInstruction, tags.meta], color: c('keyword') },
                    { tag: [tags.operator, tags.punctuation, tags.bracket, tags.separator], color: c('text') },
                    { tag: [tags.heading], color: c('keyword'), fontWeight: 'bold' },
                    { tag: tags.strong, fontWeight: 'bold' },
                    { tag: tags.emphasis, fontStyle: 'italic' },
                    { tag: tags.strikethrough, textDecoration: 'line-through' },
                    { tag: [tags.link, tags.url], color: c('string'), textDecoration: 'underline' },
                    { tag: tags.invalid, color: c('invalid') },
                ]),
            );
        });

    // Lint extension (gutter + token theme) built once per page and shared across editors.
    const lintSupport = () =>
        once('lint', async () => {
            const [mod, { EditorView }] = await Promise.all([import('@codemirror/lint'), import('codemirror')]);
            return {
                lint: mod,
                extension: [
                    mod.lintGutter(),
                    EditorView.theme({
                        '.cm-lintRange-error': { backgroundImage: 'none', textDecoration: 'underline wavy var(--dlabsos-danger)', textUnderlineOffset: '0.2em' },
                        '.cm-lintRange-warning': { backgroundImage: 'none', textDecoration: 'underline wavy var(--dlabsos-warn)', textUnderlineOffset: '0.2em' },
                        '.cm-lintRange-info': { backgroundImage: 'none', textDecoration: 'underline wavy var(--dlabsos-blue)', textUnderlineOffset: '0.2em' },
                        '.cm-lintRange-active': { backgroundColor: 'color-mix(in srgb, var(--dlabsos-warn) 18%, transparent)' },
                        '.cm-lintPoint-error:after': { borderBottomColor: 'var(--dlabsos-danger)' },
                        '.cm-lintPoint-warning:after': { borderBottomColor: 'var(--dlabsos-warn)' },
                        '.cm-lintPoint-info:after': { borderBottomColor: 'var(--dlabsos-blue)' },
                        '.cm-diagnostic-error': { borderLeftColor: 'var(--dlabsos-danger)' },
                        '.cm-diagnostic-warning': { borderLeftColor: 'var(--dlabsos-warn)' },
                        '.cm-diagnostic-info': { borderLeftColor: 'var(--dlabsos-blue)' },
                        '.cm-tooltip.cm-tooltip-lint, .cm-tooltip-hover': {
                            backgroundColor: 'var(--dlabsos-surface-strong)',
                            color: 'var(--dlabsos-text)',
                            border: '1px solid var(--dlabsos-panel-border)',
                            borderRadius: 'var(--dlabsos-radius-sm)',
                        },
                    }),
                ],
            };
        });

    const completionTheme = (EditorView) =>
        EditorView.theme({
            '.cm-tooltip.cm-tooltip-autocomplete': {
                backgroundColor: 'var(--dlabsos-surface-strong)',
                color: 'var(--dlabsos-text)',
                border: '1px solid var(--dlabsos-panel-border)',
                borderRadius: 'var(--dlabsos-radius-sm)',
                overflow: 'hidden',
            },
            '.cm-tooltip.cm-tooltip-autocomplete > ul': { fontFamily: 'var(--font-mono)', maxHeight: '16rem' },
            '.cm-tooltip.cm-tooltip-autocomplete > ul > li[aria-selected]': { backgroundColor: 'color-mix(in srgb, var(--dlabsos-blue) 22%, transparent)', color: 'var(--dlabsos-text)' },
            '.cm-completionDetail': { color: 'inherit', opacity: '0.7', marginLeft: '0.75em' },
        });

    async function languageExtension(l) {
        const key = normalize(l);
        if (!SUPPORT[key]) return [];
        const [support, highlight] = await Promise.all([SUPPORT[key](), TOKEN_STYLED.has(key) ? tokenHighlight() : []]);
        return [support, highlight];
    }
</script>

<script>
    import { onMount, onDestroy, createEventDispatcher } from 'svelte';
    import { t } from '../../../lib/i18n/index.js';

    export let value = '';
    export let language = '';
    export let readonly = false;
    export let readOnly = undefined;
    export let lineWrapping = false;
    /** @type {Array<{line: number, column?: number, endLine?: number, endColumn?: number, severity?: 'error'|'warning'|'info', message: string}> | null} */
    export let diagnostics = null;
    export let ariaLabel = '';
    export let fill = false;
    /** @type {{trigger: RegExp|string, source: (query: string, opts: {signal: AbortSignal}) => Promise<Array<{label: string, detail?: string, insert?: string, kind?: string}>>, debounceMs?: number} | null} */
    export let completions = null;
    /** Extra CodeMirror extensions (e.g. a package's highlight style), applied after the built-in theme; pass a stable reference, a new one reconfigures. */
    export let extensions = [];
    /** Built-in highlight palette for code languages: '' (CodeMirror default) or 'vscode' (the package sets --dc-syn-*). */
    export let syntaxTheme = '';

    const dispatch = createEventDispatcher();
    let el;
    let view;
    let contentObserver = null;
    let destroyed = false;

    // CodeMirror, languages and lint load via import() to stay out of the kernel boot bundle; references are kept for reactive blocks.
    let cm = null;
    let lib = null;
    let lint = null;
    let comps = null;
    let lintOn = false;
    let langSeq = 0;
    let diagSeq = 0;
    let pendingReveal = null;
    let pendingInserts = [];
    let applied;
    let completionOn = false;
    let completionRunner = null;
    let completionExt = null;

    $: effectiveReadOnly = readOnly ?? readonly;
    $: label = ariaLabel || $t('codeEditor.label');

    const wrapExt = (on) => (on ? cm.EditorView.lineWrapping : []);
    const attrExt = (text) => (text ? cm.EditorView.contentAttributes.of({ 'aria-label': text }) : []);

    onMount(async () => {
        const [{ EditorView, basicSetup }, { EditorState, EditorSelection, Compartment }, pure, initialLang, palette] = await Promise.all([
            import('codemirror'),
            import('@codemirror/state'),
            pureLib(),
            languageExtension(language).catch(() => []),
            syntaxTheme === 'vscode' ? vscodeHighlight().catch(() => []) : Promise.resolve([]),
        ]);
        if (destroyed) return;

        cm = { EditorView, EditorState, EditorSelection };
        lib = pure;
        comps = { lang: new Compartment(), ro: new Compartment(), wrap: new Compartment(), attr: new Compartment(), lint: new Compartment(), complete: new Compartment(), extra: new Compartment() };
        // Source is read from current props per query; installed via languageData to merge with basicSetup's autocompletion().
        completionRunner = pure.createQueryRunner();
        const completionSource = pure.createCompletionSource(() => completions, completionRunner);
        completionExt = [EditorState.languageData.of(() => [{ autocomplete: completionSource }]), completionTheme(EditorView)];
        completionOn = isCompletionConfig(completions);

        // CodeMirror theme uses our var() tokens, so light/dark follow without a separate CM theme.
        const theme = EditorView.theme({
            '&': { color: 'var(--dlabsos-text)', backgroundColor: 'var(--dlabsos-input-bg)', fontSize: 'var(--dlabsos-fs-xs)' },
            '.cm-content': { fontFamily: 'var(--font-mono)', caretColor: 'var(--dlabsos-text)' },
            '.cm-gutters': { backgroundColor: 'var(--dlabsos-panel-bg-muted)', color: 'var(--dlabsos-text-muted)', border: 'none' },
            '.cm-activeLine': { backgroundColor: 'var(--dlabsos-surface-hover)' },
            '.cm-activeLineGutter': { backgroundColor: 'transparent' },
            '.cm-cursor': { borderLeftColor: 'var(--dlabsos-text)' },
            '&.cm-focused': { outline: 'none' },
        });

        view = new EditorView({
            parent: el,
            state: EditorState.create({
                doc: value,
                extensions: [
                    basicSetup,
                    comps.lang.of(initialLang),
                    comps.ro.of(EditorState.readOnly.of(effectiveReadOnly)),
                    comps.wrap.of(wrapExt(lineWrapping)),
                    comps.attr.of(attrExt(label)),
                    comps.lint.of([]),
                    comps.complete.of(completionOn ? completionExt : []),
                    theme,
                    palette,
                    comps.extra.of(extensions ?? []),
                    EditorView.updateListener.of((u) => {
                        if (u.docChanged) {
                            value = u.state.doc.toString();
                            dispatch('change', value);
                        }
                    }),
                ],
            }),
        });

        const queued = pendingInserts;
        pendingInserts = [];
        queued.forEach((args) => insertText(...args));
        if (pendingReveal) {
            revealLine(...pendingReveal);
            pendingReveal = null;
        }
        // A CSS font-size change (editor zoom) moves every line, but CodeMirror only re-measures on scroller resizes;
        // without this the gutter keeps the old line heights and the numbers drift.
        contentObserver = new ResizeObserver(() => view?.requestMeasure());
        contentObserver.observe(view.contentDOM);
    });
    onDestroy(() => {
        destroyed = true;
        completionRunner?.cancel();
        contentObserver?.disconnect();
        contentObserver = null;
        view?.destroy();
        view = null;
    });

    function isCompletionConfig(c) {
        return !!c && typeof c === 'object' && typeof c.source === 'function' && (c.trigger instanceof RegExp || (typeof c.trigger === 'string' && c.trigger !== ''));
    }

    /** Inserts text at the cursor (replacing the selection) and focuses the editor; `select: true` selects the inserted text. Queued until the editor is ready. */
    export function insertText(text, { select = false } = {}) {
        if (!view) {
            pendingInserts.push([text, { select }]);
            return;
        }
        if (effectiveReadOnly) return;
        const insert = lib.normalizeEol(text);
        const { EditorSelection } = cm;
        view.dispatch(
            view.state.changeByRange((range) => ({
                changes: { from: range.from, to: range.to, insert },
                range: select ? EditorSelection.range(range.from, range.from + insert.length) : EditorSelection.cursor(range.from + insert.length),
            })),
            { scrollIntoView: true, userEvent: 'input' },
        );
        view.focus();
    }

    /** Primary selection `{from, to, text}` (UTF-16 doc offsets, `\n` line ends); null before the editor is ready. */
    export function getSelection() {
        if (!view) return null;
        const { from, to } = view.state.selection.main;
        return { from, to, text: view.state.sliceDoc(from, to) };
    }

    function setCompletions(c) {
        const on = isCompletionConfig(c);
        if (on === completionOn) return;
        completionOn = on;
        if (!on) completionRunner.cancel();
        view.dispatch({ effects: comps.complete.reconfigure(on ? completionExt : []) });
    }

    /** Puts the cursor at a 1-based line (and column), scrolls it to the middle and focuses the editor. */
    export function revealLine(line, column) {
        if (!view) {
            pendingReveal = [line, column];
            return;
        }
        const pos = lib.positionOf(view.state.doc, line, column);
        if (pos === null) return;
        view.dispatch({ selection: { anchor: pos }, effects: cm.EditorView.scrollIntoView(pos, { y: 'center' }) });
        view.focus();
    }

    function syncValue(next) {
        const text = lib.normalizeEol(next);
        if (text !== view.state.doc.toString()) view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: text } });
    }

    async function setLanguage(l) {
        const seq = ++langSeq;
        const ext = await languageExtension(l).catch(() => []);
        if (seq !== langSeq || !view) return;
        view.dispatch({ effects: comps.lang.reconfigure(ext) });
    }

    async function applyDiagnostics(items) {
        // A parent writing array/object literals re-triggers this block in legacy Svelte; an identical array is not reapplied.
        if (items === applied) return;
        applied = items;
        const seq = ++diagSeq;
        if (!Array.isArray(items)) {
            if (lint && lintOn) {
                view.dispatch(lint.lint.setDiagnostics(view.state, []));
                view.dispatch({ effects: comps.lint.reconfigure([]) });
                lintOn = false;
            }
            return;
        }
        if (!lint) {
            const loaded = await lintSupport().catch(() => null);
            if (!loaded || destroyed || !view) return;
            lint = loaded;
        }
        if (seq !== diagSeq) return;
        if (!lintOn) {
            view.dispatch({ effects: comps.lint.reconfigure(lint.extension) });
            lintOn = true;
        }
        view.dispatch(lint.lint.setDiagnostics(view.state, lib.mapDiagnostics(view.state.doc, items)));
    }

    // Sync external value into the editor (skip when equal after line-ending normalization); the `view` guard ensures the lazy module is ready.
    $: if (view) syncValue(value);
    $: if (view) setLanguage(language);
    $: if (view) view.dispatch({ effects: comps.ro.reconfigure(cm.EditorState.readOnly.of(effectiveReadOnly)) });
    $: if (view) view.dispatch({ effects: comps.wrap.reconfigure(wrapExt(lineWrapping)) });
    $: if (view) view.dispatch({ effects: comps.attr.reconfigure(attrExt(label)) });
    // Diagnostics map onto the current doc via a state effect, leaving cursor, selection and undo history untouched.
    $: if (view) applyDiagnostics(diagnostics);
    // Only toggling the presence of completions reconfigures; new object contents are read by the source on the next query.
    $: if (view) setCompletions(completions);
    $: if (view) view.dispatch({ effects: comps.extra.reconfigure(extensions ?? []) });
</script>

<div class="dlabsos-codemirror" class:fill bind:this={el}></div>

<style>
    @layer dlabsos.components {
    /* Wrapper is in this template: plain scoped selector. */
    .dlabsos-codemirror {
        border: 1px solid var(--dlabsos-panel-border);
        border-radius: var(--dlabsos-radius-md);
        overflow: hidden;
    }
    /* `.cm-editor` is generated by CodeMirror outside the template: :global. */
    .dlabsos-codemirror :global(.cm-editor) { max-height: 22rem; }
    .dlabsos-codemirror.fill { height: 100%; min-height: 0; }
    .dlabsos-codemirror.fill :global(.cm-editor) { height: 100%; max-height: none; }
    }
</style>
