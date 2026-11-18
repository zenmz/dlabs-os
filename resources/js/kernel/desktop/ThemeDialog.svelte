<script>
    import { Modal, Button } from '@dlabsos/ui';
    import { t } from '@dlabsos/i18n';
    import { theme, setTheme } from './themeStore.js';

    export let onClose = () => {};

    // Bukan <select> — kartu preview visual ala macOS System Settings ▸
    // Appearance, klik = langsung apply (tidak ada tombol "Terapkan" terpisah).
    const OPTIONS = [
        { value: 'light', key: 'welcomeWizard.theme.light' },
        { value: 'dark', key: 'welcomeWizard.theme.dark' },
        { value: 'auto', key: 'welcomeWizard.theme.auto' },
    ];
</script>

<Modal bare shadow={false} draggable={false} label={$t('themeDialog.modalLabel')} on:backdrop={onClose}>
    <div class="theme-picker">
        <div class="theme-picker-header">
            <h2>{$t('themeDialog.title')}</h2>
            <Button variant="ghost" size="sm" on:click={onClose}>✕</Button>
        </div>

        <p class="theme-picker-hint">{$t('themeDialog.hint')}</p>

        <div class="theme-picker-options">
            {#each OPTIONS as opt (opt.value)}
                <button
                    type="button"
                    class="theme-option theme-option-{opt.value}"
                    class:is-selected={$theme === opt.value}
                    on:click={() => setTheme(opt.value)}
                >
                    <span class="theme-preview">
                        <span class="theme-preview-bar"></span>
                        <span class="theme-preview-window"></span>
                        <span class="theme-preview-dock">
                            <span class="theme-preview-dot"></span>
                            <span class="theme-preview-dot"></span>
                        </span>
                        {#if $theme === opt.value}
                            <span class="theme-option-check" aria-hidden="true">✓</span>
                        {/if}
                    </span>
                    <span class="theme-option-label">{$t(opt.key)}</span>
                </button>
            {/each}
        </div>
    </div>
</Modal>

<style>
    .theme-picker {
        width: min(26rem, 92vw);
        border-radius: var(--dlabsos-radius-xl);
        border: 1px solid var(--dlabsos-surface-border);
        background: var(--dlabsos-surface);
        backdrop-filter: blur(4px) saturate(180%);
        box-shadow: 0 24px 48px -12px rgb(30 41 59 / 0.4);
        padding: 0 1.1rem 1.2rem;
        box-sizing: border-box;
    }

    .theme-picker-header {
        display: flex;
        align-items: center;
        justify-content: space-between;
        padding: 0.9rem 0 0.4rem;
    }

    .theme-picker-header h2 {
        margin: 0;
        font-size: 0.95rem;
        font-weight: 600;
        color: var(--dlabsos-text);
    }

    .theme-picker-hint {
        margin: 0 0 1rem;
        font-size: 0.75rem;
        color: var(--dlabsos-text-muted);
    }

    .theme-picker-options {
        display: grid;
        grid-template-columns: repeat(3, 1fr);
        gap: 0.75rem;
    }

    .theme-option {
        display: flex;
        flex-direction: column;
        align-items: center;
        gap: 0.45rem;
        border: none;
        background: transparent;
        padding: 0;
        cursor: pointer;
    }

    .theme-preview {
        position: relative;
        width: 100%;
        aspect-ratio: 4 / 3;
        border-radius: var(--dlabsos-radius-md);
        overflow: hidden;
        border: 2px solid transparent;
        box-shadow: 0 4px 10px -4px rgb(15 23 42 / 0.35);
        transition: border-color 150ms ease, box-shadow 150ms ease, transform 150ms ease;
    }

    .theme-option:hover .theme-preview {
        transform: translateY(-2px);
    }

    .theme-option.is-selected .theme-preview {
        border-color: var(--dlabsos-blue);
        box-shadow: 0 0 0 3px rgb(var(--dlabsos-blue-rgb) / 0.35), 0 4px 10px -4px rgb(15 23 42 / 0.35);
    }

    .theme-preview-bar {
        position: absolute;
        inset: 0 0 auto 0;
        height: 22%;
    }

    .theme-preview-window {
        position: absolute;
        top: 34%;
        left: 14%;
        width: 46%;
        height: 40%;
        border-radius: var(--dlabsos-radius-sm);
        background: rgb(255 255 255 / 0.35);
        border: 1px solid rgb(255 255 255 / 0.5);
    }

    .theme-preview-dock {
        position: absolute;
        left: 8%;
        top: 30%;
        bottom: 30%;
        width: 10%;
        border-radius: var(--dlabsos-radius-full);
        display: flex;
        flex-direction: column;
        align-items: center;
        justify-content: center;
        gap: 0.2rem;
        background: rgb(255 255 255 / 0.25);
    }

    .theme-preview-dot {
        width: 45%;
        aspect-ratio: 1;
        border-radius: 50%;
        background: var(--dlabsos-blue);
    }

    .theme-preview-dot:last-child {
        background: var(--dlabsos-green);
    }

    .theme-option-check {
        position: absolute;
        right: 0.35rem;
        bottom: 0.35rem;
        width: 1.1rem;
        height: 1.1rem;
        border-radius: 50%;
        background: var(--dlabsos-blue);
        color: #fff;
        font-size: 0.65rem;
        line-height: 1.1rem;
        text-align: center;
    }

    .theme-option-label {
        font-size: 0.75rem;
        font-weight: 500;
        color: var(--dlabsos-text);
    }

    /* Light: langit terang + window putih. */
    .theme-option-light .theme-preview {
        background: linear-gradient(160deg, #eef4fa 0%, #dbe9f3 100%);
    }

    .theme-option-light .theme-preview-bar {
        background: rgb(255 255 255 / 0.75);
    }

    /* Dark: navy gelap ala palet --dlabsos-surface dark mode. */
    .theme-option-dark .theme-preview {
        background: linear-gradient(160deg, #1b2735 0%, #0f1720 100%);
    }

    .theme-option-dark .theme-preview-bar {
        background: rgb(15 23 32 / 0.75);
    }

    .theme-option-dark .theme-preview-window {
        background: rgb(255 255 255 / 0.1);
        border-color: rgb(255 255 255 / 0.18);
    }

    .theme-option-dark .theme-preview-dock {
        background: rgb(255 255 255 / 0.08);
    }

    /* Auto: separuh terang separuh gelap, persis ikon "Auto" macOS. */
    .theme-option-auto .theme-preview {
        background: linear-gradient(90deg, #eef4fa 0%, #eef4fa 50%, #0f1720 50%, #0f1720 100%);
    }

    .theme-option-auto .theme-preview-bar {
        background: linear-gradient(
            90deg,
            rgb(255 255 255 / 0.75) 0%,
            rgb(255 255 255 / 0.75) 50%,
            rgb(15 23 32 / 0.75) 50%,
            rgb(15 23 32 / 0.75) 100%
        );
    }
</style>
