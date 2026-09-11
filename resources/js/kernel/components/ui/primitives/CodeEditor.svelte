<!--
  CodeEditor — editor kode dengan syntax-highlight, di atas CodeMirror 6. Tema
  di-override ke token --dlabsos-* (theme-aware). `language`: php|javascript|json|yaml
  (selain itu polos). bind:value dua-arah; `readonly`. Untuk tampil-saja ringan
  tanpa CodeMirror pakai <CodeBlock>. @dlabsos/ui.
-->
<script>
    import { onMount, onDestroy, createEventDispatcher } from 'svelte';

    export let value = '';
    export let language = ''; // php | javascript | json | ''
    export let readonly = false;

    const dispatch = createEventDispatcher();
    let el;
    let view;
    let destroyed = false;

    // CodeMirror + bahasa di-load lazy (dynamic import di onMount, pola sama
    // seperti Chart.svelte → apexcharts) supaya lib berat (~ratusan KB) tidak
    // ikut bundle boot kernel. Referensi modul disimpan di sini karena langExt()
    // + blok reaktif di bawah butuh aksesnya setelah view siap.
    let EditorStateRef;
    let langFns = {};
    let langComp;
    let roComp;

    function langExt(l) {
        if (l === 'php') return langFns.php ? langFns.php() : [];
        if (l === 'javascript' || l === 'js') return langFns.javascript ? langFns.javascript() : [];
        if (l === 'json') return langFns.json ? langFns.json() : [];
        if (l === 'yaml' || l === 'yml') return langFns.yaml ? langFns.yaml() : [];
        return [];
    }

    onMount(async () => {
        const [{ EditorView, basicSetup }, { EditorState, Compartment }, { php }, { javascript }, { json }, { yaml }] =
            await Promise.all([
                import('codemirror'),
                import('@codemirror/state'),
                import('@codemirror/lang-php'),
                import('@codemirror/lang-javascript'),
                import('@codemirror/lang-json'),
                import('@codemirror/lang-yaml'),
            ]);
        if (destroyed) return;

        EditorStateRef = EditorState;
        langFns = { php, javascript, json, yaml };
        langComp = new Compartment();
        roComp = new Compartment();

        // Tema CodeMirror pakai var() token kita → ikut light/dark tanpa tema CM terpisah.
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
                    langComp.of(langExt(language)),
                    roComp.of(EditorState.readOnly.of(readonly)),
                    theme,
                    EditorView.updateListener.of((u) => {
                        if (u.docChanged) {
                            value = u.state.doc.toString();
                            dispatch('change', value);
                        }
                    }),
                ],
            }),
        });
    });
    onDestroy(() => {
        destroyed = true;
        view?.destroy();
    });

    // Sinkron nilai eksternal → editor (tanpa loop: kalau sama, skip). Guard `view`
    // memastikan modul lazy sudah siap sebelum blok ini menyentuh langComp/roComp/EditorStateRef.
    $: if (view && value !== view.state.doc.toString()) {
        view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: value } });
    }
    $: if (view) view.dispatch({ effects: langComp.reconfigure(langExt(language)) });
    $: if (view) view.dispatch({ effects: roComp.reconfigure(EditorStateRef.readOnly.of(readonly)) });
</script>

<div class="dlabsos-codemirror" bind:this={el}></div>

<style>
    @layer dlabsos.components {
    /* Wrapper CodeMirror ada di template ini → selektor scoped biasa. */
    .dlabsos-codemirror {
        border: 1px solid var(--dlabsos-panel-border);
        border-radius: var(--dlabsos-radius-md);
        overflow: hidden;
    }
    /* `.cm-editor` di-generate CodeMirror di dalam wrapper (di luar template) → :global. */
    .dlabsos-codemirror :global(.cm-editor) { max-height: 22rem; }
    }
</style>
