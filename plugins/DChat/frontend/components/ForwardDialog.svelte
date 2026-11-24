<script>
    // Rendered through ctx.ui.dialog, which the useDchat context does not reach, so stores come in as props.
    import { Input, Icon, Muted } from '@dlabsos/ui';
    import PeerSigil from './PeerSigil.svelte';
    import GroupAvatar from './GroupAvatar.svelte';
    import { scopedT } from '@dlabsos/i18n';
    const t = scopedT('dchat');

    export let chat;
    export let view;
    export let message;
    export let close = () => {};

    let query = '';
    let busy = false;

    $: targets = chat.convList.filter((c) => c.id !== chat.selectedId);
    $: filtered = query.trim()
        ? targets.filter((c) => c.title.toLowerCase().includes(query.trim().toLowerCase()))
        : targets;

    async function pick(conv) {
        if (busy) return;
        busy = true;
        try {
            if (await view.forwardTo(conv, message)) close();
        } finally {
            busy = false;
        }
    }
</script>

<div class="dlabsos-dialog-frame fd-frame">
    <div class="fd-header">
        <span class="fd-title">{$t('ui.forward.title')}</span>
        <button class="fd-icon-btn" type="button" aria-label={$t('ui.forward.close')} on:click={() => close()}>
            <Icon name="x" size={16} />
        </button>
    </div>
    <Input bind:value={query} placeholder={$t('ui.forward.search')} autocomplete="off" data-autofocus />
    <div class="fd-list">
        {#if targets.length === 0}
            <Muted>{$t('ui.forward.empty')}</Muted>
        {:else if filtered.length === 0}
            <Muted>{$t('ui.forward.noMatch')}</Muted>
        {:else}
            {#each filtered as conv (conv.id)}
                <button class="fd-row" type="button" disabled={busy} on:click={() => pick(conv)}>
                    {#if conv.kind === 'group'}
                        <GroupAvatar group={conv.group} topic={conv.topic} size={32} />
                    {:else}
                        <PeerSigil id={conv.peer} variant="peer" size={32} />
                    {/if}
                    <span class="fd-row-name">{conv.title}</span>
                </button>
            {/each}
        {/if}
    </div>
</div>

<style>
    @layer dlabsos.components {
        .fd-frame {
            width: 22rem; max-height: 32rem; display: flex; flex-direction: column;
            gap: var(--dlabsos-space-2); padding: var(--dlabsos-space-4);
            background: var(--dlabsos-panel-bg); border: 1px solid var(--dlabsos-panel-border);
            border-radius: var(--dlabsos-radius-lg); box-shadow: var(--dlabsos-shadow-lg); overflow: hidden;
        }
        .fd-header { display: flex; align-items: center; gap: var(--dlabsos-space-2); }
        .fd-title { flex: 1; font-weight: 700; font-size: 1rem; }
        .fd-icon-btn {
            border: none; background: transparent; color: var(--dlabsos-text-muted); cursor: pointer;
            display: grid; place-items: center; padding: 0.25rem; border-radius: var(--dlabsos-radius-full);
        }
        .fd-icon-btn:hover { background: var(--dlabsos-surface-soft); color: var(--dlabsos-text); }
        .fd-list { display: flex; flex-direction: column; gap: 2px; overflow-y: auto; min-height: 0; }
        .fd-row {
            display: flex; align-items: center; gap: var(--dlabsos-space-2); width: 100%;
            padding: var(--dlabsos-space-2); border: none; background: transparent;
            border-radius: var(--dlabsos-radius-md); cursor: pointer; text-align: left; color: inherit;
        }
        .fd-row:hover:not(:disabled) { background: var(--dlabsos-surface-soft); }
        .fd-row:disabled { opacity: 0.6; cursor: progress; }
        .fd-row-name { font-weight: 600; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
    }
</style>
