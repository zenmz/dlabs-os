<!--
  MediaViewer — lightbox gambar (zoom, putar, geser, navigasi) di atas viewerjs yang
  dimuat lazy saat pertama dibuka. `items` = [{ src, thumb?, alt?, title? }];
  `bind:open` + `bind:index` mengendalikan tampilan; event `close` saat ditutup
  (Esc, klik latar, tombol tutup). Daftar gambar sumber tersembunyi dan lazy, jadi
  aman untuk galeri besar. @dlabsos/ui.
-->
<script>
    import { createEventDispatcher, onDestroy, tick } from 'svelte';

    export let items = [];
    export let open = false;
    export let index = 0;
    export let zIndex = 2100;

    const dispatch = createEventDispatcher();

    let listEl;
    let viewer = null;
    let builtFor = null;
    let showing = false;
    let destroyed = false;
    let building = null;

    function ensureViewer() {
        if (viewer && builtFor === items) return Promise.resolve(viewer);
        if (!building) building = build().finally(() => (building = null));
        return building;
    }

    async function build() {
        const [{ default: Viewer }] = await Promise.all([import('viewerjs'), import('viewerjs/dist/viewer.css')]);
        await tick();
        if (destroyed || !listEl) return null;
        if (viewer && builtFor === items) return viewer;
        viewer?.destroy();
        viewer = new Viewer(listEl, {
            className: 'dlabsos-mediaviewer',
            url: 'data-original',
            zIndex,
            navbar: items.length > 1,
            title: [1, (image) => image.alt],
            toolbar: {
                zoomIn: 1,
                zoomOut: 1,
                oneToOne: 1,
                reset: 1,
                prev: items.length > 1,
                next: items.length > 1,
                rotateLeft: 1,
                rotateRight: 1,
            },
            transition: true,
            viewed(e) {
                index = e.detail.index;
            },
            hidden() {
                showing = false;
                open = false;
                dispatch('close');
            },
        });
        builtFor = items;
        return viewer;
    }

    async function show() {
        if (!items.length) {
            open = false;
            return;
        }
        const v = await ensureViewer();
        if (!v || !open || showing) return;
        showing = true;
        v.view(Math.min(Math.max(index, 0), items.length - 1));
    }

    $: if (open && !showing) show();
    $: if (!open && showing) viewer?.hide();

    onDestroy(() => {
        destroyed = true;
        viewer?.destroy();
        viewer = null;
    });
</script>

<ul class="dlabsos-mediaviewer-source" bind:this={listEl} hidden>
    {#each items as item}
        <li><img src={item.thumb || item.src} data-original={item.src} alt={item.alt || item.title || ''} loading="lazy" /></li>
    {/each}
</ul>

<style>
    @layer dlabsos.components {
    .dlabsos-mediaviewer-source { display: none; }
    :global(.dlabsos-mediaviewer .viewer-toolbar > ul > li),
    :global(.dlabsos-mediaviewer .viewer-button) {
        background-color: var(--dlabsos-overlay-backdrop);
    }
    :global(.dlabsos-mediaviewer .viewer-toolbar > ul > li:hover),
    :global(.dlabsos-mediaviewer .viewer-button:hover) {
        background-color: var(--dlabsos-blue);
    }
    :global(.dlabsos-mediaviewer .viewer-title) {
        font-size: var(--dlabsos-fs-sm);
        color: var(--dlabsos-text-on-accent);
    }
    :global(.dlabsos-mediaviewer .viewer-navbar) { background-color: var(--dlabsos-overlay-backdrop); }
    :global(.dlabsos-mediaviewer .viewer-list > .viewer-active) { border-color: var(--dlabsos-blue); }
    }
</style>
