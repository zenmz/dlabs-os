<script>
    import { Modal, Button, Input } from '@dlabsos/ui';
    import { t, tSync } from '@dlabsos/i18n';
    import { setBackground, resetBackground, uploadBackground } from './backgroundStore.js';

    export let onClose = () => {};

    let query = '';
    let results = [];
    let loading = false;
    let error = null;
    let searched = false;

    async function search() {
        const q = query.trim();
        if (!q) return;
        loading = true;
        error = null;
        searched = true;
        try {
            const res = await fetch(`/api/unsplash/search?q=${encodeURIComponent(q)}`);
            if (!res.ok) {
                const body = await res.json().catch(() => null);
                throw new Error(body?.message ?? tSync('backgroundPicker.error.searchFailed', { status: res.status }));
            }
            const data = await res.json();
            results = data.results ?? [];
        } catch (err) {
            error = err.message;
            results = [];
        } finally {
            loading = false;
        }
    }

    function onSubmit(event) {
        event.preventDefault();
        search();
    }

    function choose(photo) {
        setBackground({
            full: photo.full,
            photographer: photo.photographer,
            photographer_url: photo.photographer_url,
            download_location: photo.download_location,
        });
        onClose();
    }

    let fileInput;

    const mb = (bytes) => `${(bytes / 1048576).toFixed(1)} MB`;

    async function onFile(event) {
        const file = event.currentTarget.files?.[0];
        event.currentTarget.value = '';
        if (!file) return;
        loading = true;
        error = null;
        try {
            await uploadBackground(file);
            onClose();
        } catch (err) {
            error = err.status === 413
                ? tSync(err.max ? 'backgroundPicker.error.tooLarge' : 'backgroundPicker.error.tooLargeUnknown', { size: mb(err.size), max: mb(err.max) })
                : err.status === 422
                  ? tSync('backgroundPicker.error.invalidImage')
                  : tSync('backgroundPicker.error.uploadFailed', { message: err.message });
        } finally {
            loading = false;
        }
    }

    function useDefault() {
        resetBackground();
        onClose();
    }
</script>

<Modal bare shadow={false} draggable={false} label={$t('backgroundPicker.modalLabel')} on:backdrop={onClose}>
    <div class="bg-picker">
        <div class="bg-picker-header">
            <h2>{$t('backgroundPicker.title')}</h2>
            <Button variant="ghost" size="sm" on:click={onClose}>✕</Button>
        </div>

        <form class="bg-picker-search" on:submit={onSubmit}>
            <div class="bg-picker-search-field">
                <Input
                    placeholder={$t('backgroundPicker.searchPlaceholder')}
                    bind:value={query}
                />
            </div>
            <Button variant="primary" type="submit" disabled={loading || !query.trim()}>{$t('backgroundPicker.search')}</Button>
        </form>

        <div class="bg-picker-actions">
            <button type="button" class="bg-picker-link" on:click={() => fileInput.click()} disabled={loading}>{$t('backgroundPicker.upload')}</button>
            <span class="bg-picker-sep" aria-hidden="true">·</span>
            <button type="button" class="bg-picker-link" on:click={useDefault} disabled={loading}>{$t('backgroundPicker.useDefault')}</button>
            <input bind:this={fileInput} type="file" accept="image/jpeg,image/png,image/webp,image/gif" hidden on:change={onFile} />
        </div>

        <div class="bg-picker-body">
            {#if loading}
                <p class="bg-picker-status">{searched ? $t('backgroundPicker.status.searching') : $t('backgroundPicker.status.uploading')}</p>
            {:else if error}
                <p class="bg-picker-status bg-picker-error">{error}</p>
            {:else if searched && results.length === 0}
                <p class="bg-picker-status">{$t('backgroundPicker.status.noResults')}</p>
            {:else if results.length > 0}
                <div class="bg-picker-grid">
                    {#each results as photo (photo.id)}
                        <button
                            class="bg-picker-item"
                            style="background-color:{photo.color}"
                            on:click={() => choose(photo)}
                            title={photo.description ?? $t('backgroundPicker.usePhoto')}
                        >
                            <img src={photo.thumb} alt={photo.description ?? ''} loading="lazy" />
                            <span class="bg-picker-credit">{photo.photographer}</span>
                        </button>
                    {/each}
                </div>
            {:else}
                <p class="bg-picker-status">{$t('backgroundPicker.status.prompt')}</p>
            {/if}
        </div>
    </div>
</Modal>

<style>
    /* One 16px gutter on every side; outer radius xl, thumbnails md so corners nest. */
    .bg-picker {
        --gutter: 1rem;
        width: min(42rem, 92vw);
        max-height: 80vh;
        display: flex;
        flex-direction: column;
        border-radius: var(--dlabsos-radius-xl);
        border: 1px solid var(--dlabsos-surface-border);
        background: var(--dlabsos-surface);
        backdrop-filter: blur(4px) saturate(180%);
        box-shadow: 0 24px 48px -12px rgb(30 41 59 / 0.4);
        overflow: hidden;
    }

    .bg-picker-header {
        display: flex;
        align-items: center;
        justify-content: space-between;
        padding: 0.75rem 0.5rem 1rem var(--gutter);
    }

    .bg-picker-header h2 {
        margin: 0;
        font-size: 0.95rem;
        font-weight: 600;
        color: var(--dlabsos-text);
    }

    .bg-picker-search {
        display: flex;
        gap: 0.5rem;
        padding: 0 var(--gutter);
        align-items: center;
    }

    .bg-picker-search-field {
        flex: 1;
    }

    .bg-picker-search-field :global(input) {
        border-radius: var(--dlabsos-radius-md);
    }

    .bg-picker-actions {
        display: flex;
        align-items: center;
        gap: 0.5rem;
        padding: 0.5rem var(--gutter) 0.75rem;
        font-size: 0.8rem;
    }

    .bg-picker-link {
        border: none;
        background: none;
        padding: 0.25rem 0;
        font: inherit;
        font-weight: 500;
        color: var(--dlabsos-text);
        cursor: pointer;
        border-radius: var(--dlabsos-radius-sm);
    }

    .bg-picker-link:hover:not(:disabled) {
        color: var(--dlabsos-blue);
        text-decoration: underline;
        text-underline-offset: 2px;
    }

    .bg-picker-link:focus-visible {
        outline: 2px solid var(--dlabsos-blue);
        outline-offset: 2px;
    }

    .bg-picker-link:disabled {
        color: var(--dlabsos-text-muted);
        cursor: default;
    }

    .bg-picker-sep {
        color: var(--dlabsos-text-muted);
    }

    .bg-picker-body {
        overflow-y: auto;
        padding: 0 var(--gutter) var(--gutter);
    }

    .bg-picker-status {
        margin: 1.5rem 0;
        text-align: center;
        font-size: 0.8rem;
        color: var(--dlabsos-text-muted);
    }

    .bg-picker-error {
        color: var(--dlabsos-danger);
    }

    .bg-picker-grid {
        display: grid;
        grid-template-columns: repeat(3, 1fr);
        gap: 0.5rem;
    }

    .bg-picker-item {
        position: relative;
        aspect-ratio: 4 / 3;
        border: none;
        border-radius: var(--dlabsos-radius-md);
        overflow: hidden;
        cursor: pointer;
        padding: 0;
    }

    .bg-picker-item img {
        width: 100%;
        height: 100%;
        object-fit: cover;
        display: block;
    }

    .bg-picker-credit {
        position: absolute;
        left: 0;
        right: 0;
        bottom: 0;
        padding: 0.2rem 0.4rem;
        font-size: 0.6rem;
        color: #fff;
        background: linear-gradient(0deg, rgb(0 0 0 / 0.55), transparent);
        text-align: left;
        white-space: nowrap;
        overflow: hidden;
        text-overflow: ellipsis;
    }
</style>
