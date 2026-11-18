<!--
  RichTextEditor — editor teks kaya di atas Tiptap. Selain StarterKit (bold/italic/
  strike/heading/list/quote) kini juga: link, gambar (via URL), dan tabel. Membungkus
  atom .dlabsos-richtext*. Toolbar aktif-state ikut seleksi. bind:value (HTML). Ekstensi
  lanjutan (mention, slash-command) masih roadmap. @dlabsos/ui.
-->
<script>
    import { t as tr } from '../../../lib/i18n/index.js';
    import { onMount, onDestroy, createEventDispatcher } from 'svelte';
    import { get } from 'svelte/store';
    import BoldIcon from '@lucide/svelte/icons/bold';
    import ItalicIcon from '@lucide/svelte/icons/italic';
    import Strikethrough from '@lucide/svelte/icons/strikethrough';
    import ListIcon from '@lucide/svelte/icons/list';
    import ListOrdered from '@lucide/svelte/icons/list-ordered';
    import Quote from '@lucide/svelte/icons/quote';
    import LinkIcon from '@lucide/svelte/icons/link';
    import ImageIcon from '@lucide/svelte/icons/image';
    import TableIcon from '@lucide/svelte/icons/table';

    export let value = '<p></p>';
    export let mentions = []; // string[] — kalau diisi, aktifkan @mention
    const dispatch = createEventDispatcher();

    let el;
    let editor;
    let active = {};
    let destroyed = false;

    // Suggestion popup self-contained (tanpa tippy) — di-append ke body, diposisikan
    // di clientRect kursor. Dipakai ekstensi Mention.
    function makeSuggestion() {
        return {
            items: ({ query }) => mentions.filter((m) => m.toLowerCase().includes(query.toLowerCase())).slice(0, 6),
            render: () => {
                let box, items = [], selected = 0, command;
                const draw = () => {
                    box.innerHTML = '';
                    items.forEach((it, i) => {
                        const b = document.createElement('button');
                        b.type = 'button';
                        b.className = 'dlabsos-menu-item' + (i === selected ? ' is-selected' : '');
                        b.textContent = '@' + it;
                        b.addEventListener('mousedown', (e) => { e.preventDefault(); command({ id: it, label: it }); });
                        box.appendChild(b);
                    });
                };
                const place = (props) => {
                    const r = props.clientRect?.();
                    if (r && box) { box.style.left = r.left + 'px'; box.style.top = r.bottom + 4 + 'px'; }
                };
                return {
                    onStart: (props) => {
                        items = props.items; command = props.command; selected = 0;
                        box = document.createElement('div');
                        box.className = 'dlabsos-menu dlabsos-mention-popup';
                        document.body.appendChild(box);
                        place(props); draw();
                    },
                    onUpdate: (props) => { items = props.items; command = props.command; selected = 0; place(props); draw(); },
                    onKeyDown: (props) => {
                        const k = props.event.key;
                        if (k === 'ArrowDown') { selected = (selected + 1) % items.length; draw(); return true; }
                        if (k === 'ArrowUp') { selected = (selected - 1 + items.length) % items.length; draw(); return true; }
                        if (k === 'Enter') { if (items[selected]) command({ id: items[selected], label: items[selected] }); return true; }
                        if (k === 'Escape') { box?.remove(); return true; }
                        return false;
                    },
                    onExit: () => box?.remove(),
                };
            },
        };
    }

    function refresh() {
        if (!editor) return;
        active = {
            bold: editor.isActive('bold'),
            italic: editor.isActive('italic'),
            strike: editor.isActive('strike'),
            bullet: editor.isActive('bulletList'),
            ordered: editor.isActive('orderedList'),
            h2: editor.isActive('heading', { level: 2 }),
            quote: editor.isActive('blockquote'),
            link: editor.isActive('link'),
        };
    }

    onMount(async () => {
        // Tiptap di-load lazy (dynamic import, pola sama seperti Chart.svelte →
        // apexcharts) supaya lib editor berat tidak ikut bundle boot kernel.
        const [{ Editor }, { default: StarterKit }, { Link }, { Image }, { Table, TableRow, TableCell, TableHeader }, { Mention }] =
            await Promise.all([
                import('@tiptap/core'),
                import('@tiptap/starter-kit'),
                import('@tiptap/extension-link'),
                import('@tiptap/extension-image'),
                import('@tiptap/extension-table'),
                import('@tiptap/extension-mention'),
            ]);
        if (destroyed) return;

        editor = new Editor({
            element: el,
            extensions: [
                StarterKit,
                Link.configure({ openOnClick: false }),
                Image,
                Table.configure({ resizable: false }),
                TableRow,
                TableHeader,
                TableCell,
                ...(mentions.length ? [Mention.configure({ HTMLAttributes: { class: 'dlabsos-mention' }, suggestion: makeSuggestion() })] : []),
            ],
            content: value,
            onUpdate: ({ editor }) => {
                value = editor.getHTML();
                dispatch('change', value);
                refresh();
            },
            onSelectionUpdate: refresh,
        });
        refresh();
    });
    onDestroy(() => {
        destroyed = true;
        editor?.destroy();
    });

    const run = (fn) => () => fn(editor.chain().focus()).run();
    function setLink() {
        const url = window.prompt(get(tr)('ui.richText.linkPrompt'), active.link ? editor.getAttributes('link').href : 'https://');
        if (url === null) return;
        if (url === '') editor.chain().focus().unsetLink().run();
        else editor.chain().focus().extendMarkRange('link').setLink({ href: url }).run();
    }
    function addImage() {
        const url = window.prompt(get(tr)('ui.richText.imagePrompt'), 'https://');
        if (url) editor.chain().focus().setImage({ src: url }).run();
    }
    const addTable = run((c) => c.insertTable({ rows: 3, cols: 3, withHeaderRow: true }));
</script>

<div class="dlabsos-richtext">
    <div class="dlabsos-richtext-toolbar">
        <button class="dlabsos-richtext-tbtn" class:is-active={active.bold} type="button" aria-label={$tr('ui.richText.bold')} on:click={run((c) => c.toggleBold())}><BoldIcon size={14} strokeWidth={2.2} /></button>
        <button class="dlabsos-richtext-tbtn" class:is-active={active.italic} type="button" aria-label={$tr('ui.richText.italic')} on:click={run((c) => c.toggleItalic())}><ItalicIcon size={14} strokeWidth={2.2} /></button>
        <button class="dlabsos-richtext-tbtn" class:is-active={active.strike} type="button" aria-label={$tr('ui.richText.strike')} on:click={run((c) => c.toggleStrike())}><Strikethrough size={14} strokeWidth={2.2} /></button>
        <button class="dlabsos-richtext-tbtn" class:is-active={active.h2} type="button" aria-label={$tr('ui.richText.heading')} on:click={run((c) => c.toggleHeading({ level: 2 }))}>H2</button>
        <button class="dlabsos-richtext-tbtn" class:is-active={active.bullet} type="button" aria-label={$tr('ui.richText.bullet')} on:click={run((c) => c.toggleBulletList())}><ListIcon size={14} strokeWidth={2} /></button>
        <button class="dlabsos-richtext-tbtn" class:is-active={active.ordered} type="button" aria-label={$tr('ui.richText.ordered')} on:click={run((c) => c.toggleOrderedList())}><ListOrdered size={14} strokeWidth={2} /></button>
        <button class="dlabsos-richtext-tbtn" class:is-active={active.quote} type="button" aria-label={$tr('ui.richText.quote')} on:click={run((c) => c.toggleBlockquote())}><Quote size={14} strokeWidth={2} /></button>
        <button class="dlabsos-richtext-tbtn" class:is-active={active.link} type="button" aria-label={$tr('ui.richText.link')} on:click={setLink}><LinkIcon size={14} strokeWidth={2} /></button>
        <button class="dlabsos-richtext-tbtn" type="button" aria-label={$tr('ui.richText.image')} on:click={addImage}><ImageIcon size={14} strokeWidth={2} /></button>
        <button class="dlabsos-richtext-tbtn" type="button" aria-label={$tr('ui.richText.table')} on:click={addTable}><TableIcon size={14} strokeWidth={2} /></button>
    </div>
    <div bind:this={el}></div>
</div>

<style>
    @layer dlabsos.components {
    /* Wrapper + toolbar + tombol ada di template ini → selektor scoped biasa. */
    .dlabsos-richtext {
        border: 1px solid var(--dlabsos-panel-border);
        border-radius: var(--dlabsos-radius-md);
        overflow: hidden;
    }
    .dlabsos-richtext-toolbar {
        display: flex;
        flex-wrap: wrap;
        gap: 0.15rem;
        padding: var(--dlabsos-space-1) var(--dlabsos-space-2);
        background: var(--dlabsos-panel-bg-muted);
        border-bottom: 1px solid var(--dlabsos-divider);
    }
    .dlabsos-richtext-tbtn {
        display: inline-flex;
        align-items: center;
        justify-content: center;
        min-width: 1.7rem;
        height: 1.7rem;
        padding: 0 0.35rem;
        border: none;
        background: transparent;
        color: var(--dlabsos-text-muted);
        border-radius: var(--dlabsos-radius-sm);
        cursor: pointer;
        font-size: var(--dlabsos-fs-sm);
    }
    .dlabsos-richtext-tbtn:hover { background: var(--dlabsos-surface-hover); color: var(--dlabsos-text); }
    .dlabsos-richtext-tbtn.is-active { background: rgb(var(--dlabsos-blue-rgb) / 0.15); color: var(--dlabsos-blue); }

    /* Tipografi ProseMirror — Tailwind preflight menghapus list-style/heading/margin,
       jadi harus dikembalikan eksplisit di dalam editor. `.ProseMirror` dan seluruh
       turunannya di-generate tiptap (di luar template) → :global; awalan
       `.dlabsos-richtext` tetap scoped karena wrapper ada di template. */
    .dlabsos-richtext :global(.ProseMirror) {
        padding: var(--dlabsos-space-4);
        min-height: 7rem;
        outline: none;
        font-size: var(--dlabsos-fs-sm);
        line-height: 1.5;
        color: var(--dlabsos-text);
    }
    .dlabsos-richtext :global(.ProseMirror:focus) { outline: none; }
    .dlabsos-richtext :global(.ProseMirror > :first-child) { margin-top: 0; }
    .dlabsos-richtext :global(.ProseMirror > :last-child) { margin-bottom: 0; }
    .dlabsos-richtext :global(.ProseMirror p) { margin: 0 0 0.5rem; }
    .dlabsos-richtext :global(.ProseMirror h1) { font-size: var(--dlabsos-fs-xl); font-weight: 700; margin: 0.4rem 0 0.5rem; line-height: 1.25; }
    .dlabsos-richtext :global(.ProseMirror h2) { font-size: var(--dlabsos-fs-lg); font-weight: 700; margin: 0.4rem 0 0.4rem; line-height: 1.3; }
    .dlabsos-richtext :global(.ProseMirror h3) { font-size: var(--dlabsos-fs-md); font-weight: 700; margin: 0.3rem 0; }
    .dlabsos-richtext :global(.ProseMirror ul),
    .dlabsos-richtext :global(.ProseMirror ol) { padding-left: 1.4rem; margin: 0 0 0.5rem; }
    .dlabsos-richtext :global(.ProseMirror ul) { list-style: disc; }
    .dlabsos-richtext :global(.ProseMirror ol) { list-style: decimal; }
    .dlabsos-richtext :global(.ProseMirror li) { margin: 0.15rem 0; }
    .dlabsos-richtext :global(.ProseMirror li p) { margin: 0; }
    .dlabsos-richtext :global(.ProseMirror strong) { font-weight: 700; }
    .dlabsos-richtext :global(.ProseMirror em) { font-style: italic; }
    .dlabsos-richtext :global(.ProseMirror blockquote) {
        border-left: 3px solid var(--dlabsos-panel-border);
        padding-left: 0.7rem;
        margin: 0 0 0.5rem;
        color: var(--dlabsos-text-muted);
    }
    .dlabsos-richtext :global(.ProseMirror a) { color: var(--dlabsos-blue); text-decoration: underline; }
    .dlabsos-richtext :global(.ProseMirror table) { border-collapse: collapse; margin: 0 0 0.5rem; width: 100%; }
    .dlabsos-richtext :global(.ProseMirror td),
    .dlabsos-richtext :global(.ProseMirror th) {
        border: 1px solid var(--dlabsos-panel-border);
        padding: 0.25rem 0.4rem;
        min-width: 3rem;
    }
    .dlabsos-richtext :global(.ProseMirror th) { background: var(--dlabsos-panel-bg-muted); font-weight: 600; }
    .dlabsos-richtext :global(.ProseMirror img) { max-width: 100%; border-radius: var(--dlabsos-radius-sm); }

    /* Mention (Tiptap) — chip node di konten (di luar template) + popup suggestion
       yang di-append ke <body> lewat makeSuggestion() → keduanya :global. */
    :global(.dlabsos-mention) {
        background: rgb(var(--dlabsos-blue-rgb) / 0.15);
        color: var(--dlabsos-blue);
        border-radius: var(--dlabsos-radius-sm);
        padding: 0 0.2rem;
        font-weight: 600;
    }
    :global(.dlabsos-mention-popup) {
        position: absolute;
        z-index: 4200;
        min-width: 10rem;
        max-height: 12rem;
        overflow-y: auto;
    }
    }
</style>
