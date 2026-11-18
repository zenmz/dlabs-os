<!--
  FileDropzone — area unggah drag-and-drop + klik untuk pilih. Membungkus atom
  .dlabsos-dropzone. Emit event 'files' (FileList) saat drop/pilih. `accept` &
  `multiple` diteruskan ke input. @dlabsos/ui.
-->
<script>
    import { t as tr } from '../../../lib/i18n/index.js';
    import { createEventDispatcher } from 'svelte';
    import Upload from '@lucide/svelte/icons/upload';

    export let accept = undefined;
    export let multiple = false;
    export let label = null;

    const dispatch = createEventDispatcher();
    let dragging = false;
    let input;

    function emit(fileList) {
        if (fileList && fileList.length) dispatch('files', fileList);
    }
    function onDrop(e) {
        e.preventDefault();
        dragging = false;
        emit(e.dataTransfer?.files);
    }
</script>

<button
    class="dlabsos-dropzone"
    class:is-dragging={dragging}
    type="button"
    on:click={() => input.click()}
    on:dragover|preventDefault={() => (dragging = true)}
    on:dragleave={() => (dragging = false)}
    on:drop={onDrop}
>
    <Upload size={26} strokeWidth={1.5} />
    <span>{label ?? $tr('ui.dropzone.label')}</span>
    <input
        bind:this={input}
        type="file"
        {accept}
        {multiple}
        style="display:none"
        on:change={(e) => emit(e.currentTarget.files)}
    />
</button>

<style>
    @layer dlabsos.components {
    /* FileDropzone. */
    .dlabsos-dropzone {
        display: flex;
        flex-direction: column;
        align-items: center;
        justify-content: center;
        gap: var(--dlabsos-space-2);
        padding: var(--dlabsos-space-6) var(--dlabsos-space-4);
        border: 2px dashed var(--dlabsos-panel-border);
        border-radius: var(--dlabsos-radius-lg);
        background: var(--dlabsos-panel-bg-muted);
        color: var(--dlabsos-text-muted);
        font-size: var(--dlabsos-fs-sm);
        cursor: pointer;
        text-align: center;
    }
    .dlabsos-dropzone.is-dragging { border-color: var(--dlabsos-blue); background: rgb(var(--dlabsos-blue-rgb) / 0.08); color: var(--dlabsos-blue); }
    }
</style>
