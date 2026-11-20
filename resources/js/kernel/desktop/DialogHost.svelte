<script>
    import { Modal, Button, Input } from '@dlabsos/ui';
    import { t } from '@dlabsos/i18n';
    import { dialogs } from './dialogStore.js';

    const typedByDialog = {};

    function settle(entry, value) {
        entry.resolve(value);
        delete typedByDialog[entry.id];
    }

    function confirmDisabled(entry) {
        return entry.confirmWord != null && (typedByDialog[entry.id] ?? '') !== entry.confirmWord;
    }

    function resolveWidth(entry) {
        if (entry.width) return entry.width;
        if (entry.kind === 'confirm') return '22rem';
        return undefined;
    }

    /**
     * Which footer button is the form's default (clicked by the browser on Enter in an input).
     * Derived from `variant` so existing `ctx.ui.dialog` call sites get Enter unchanged; override via `action.submit`. The first in DOM order wins.
     */
    function actionType(action) {
        if (action.submit != null) return action.submit ? 'submit' : 'button';
        return action.variant === 'primary' || action.variant === 'danger' ? 'submit' : 'button';
    }
</script>

{#each $dialogs as entry, i (entry.id)}
    <Modal
        zIndex={2000 + i}
        width={resolveWidth(entry)}
        size={entry.size ?? null}
        wide={entry.wide}
        bare={entry.kind !== 'confirm' && !entry.chrome}
        label={entry.title ?? undefined}
        dismissible={entry.dismissible !== false}
        on:backdrop={() => settle(entry, entry.kind === 'confirm' ? false : undefined)}
    >
        {#if entry.kind === 'confirm'}
            <p class="dlabsos-modal-body-text">{entry.message}</p>
            {#if entry.confirmWord}
                <p class="dlabsos-hint">{$t('dialog.typeToConfirmBefore')} <strong>{entry.confirmWord}</strong> {$t('dialog.typeToConfirmAfter')}</p>
                <Input
                    value={typedByDialog[entry.id] ?? ''}
                    data-autofocus
                    on:input={(e) => (typedByDialog[entry.id] = e.target.value)}
                />
            {/if}
            <div class="dlabsos-modal-actions">
                <Button on:click={() => settle(entry, false)}>{$t('dialog.cancel')}</Button>
                <!-- type="submit": Enter in the confirmation-word field confirms, and stays blocked while disabled. -->
                <Button
                    variant="danger"
                    type="submit"
                    disabled={confirmDisabled(entry)}
                    on:click={() => settle(entry, true)}
                >
                    {entry.confirmLabel ?? $t('dialog.confirm')}
                </Button>
            </div>
        {:else if entry.chrome}
            {#if entry.title}<div class="dlabsos-modal-title">{entry.title}</div>{/if}
            <div class="dlabsos-modal-body">
                <svelte:component this={entry.component} {...entry.props} close={(value) => settle(entry, value)} />
            </div>
            {#if entry.actions}
                <div class="dlabsos-modal-actions">
                    {#each entry.actions as action}
                        <Button
                            variant={action.variant ?? 'default'}
                            type={actionType(action)}
                            on:click={() => action.onClick((value) => settle(entry, value))}
                        >
                            {action.label}
                        </Button>
                    {/each}
                </div>
            {/if}
        {:else}
            <svelte:component this={entry.component} {...entry.props} close={(value) => settle(entry, value)} />
        {/if}
    </Modal>
{/each}

<style>
    .dlabsos-modal-title {
        flex-shrink: 0;
        font-size: var(--dlabsos-fs-lg);
        font-weight: var(--dlabsos-fw-bold);
        color: var(--dlabsos-text);
        margin: 0 0 0.6rem;
    }

    .dlabsos-modal-body-text {
        margin: 0 0 0.5rem;
        font-size: var(--dlabsos-fs-md);
        color: var(--dlabsos-text);
    }

    .dlabsos-modal-body {
        flex: 1 1 auto;
        min-height: 0;
        min-width: 0;
        overflow-y: auto;
        overflow-x: hidden;
        display: flex;
        flex-direction: column;
        gap: 0.5rem;
    }

    .dlabsos-hint {
        margin: 0.4rem 0 0.3rem;
        font-size: 0.72rem;
        color: var(--dlabsos-text-muted);
    }

    /* .dlabsos-btn* / .dlabsos-input / .dlabsos-modal-actions are global (app.css); plugin field components rendered via <svelte:component> use them for their own footer/buttons. */
</style>
