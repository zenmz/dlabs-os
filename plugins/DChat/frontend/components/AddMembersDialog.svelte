<script>
    // Rendered through ctx.ui.dialog, so stores arrive as props (the dchat context does not reach the portal).
    import { Button, Input, Icon, Muted } from '@dlabsos/ui';
    import PeerSigil from './PeerSigil.svelte';
    import { shortId } from '../lib/format.js';
    import { scopedT } from '@dlabsos/i18n';
    const t = scopedT('dchat');

    export let chat;
    export let group;
    export let onSubmit = async () => {};
    export let close = () => {};

    let query = '';
    let picked = new Set();
    let busy = false;

    $: existing = new Set(group?.members || []);
    $: candidates = chat.contacts.filter((c) => !existing.has(c.endpoint_id));
    $: filtered = query.trim()
        ? candidates.filter((c) => (c.name || c.endpoint_id).toLowerCase().includes(query.trim().toLowerCase()))
        : candidates;

    function toggle(id) {
        const next = new Set(picked);
        next.has(id) ? next.delete(id) : next.add(id);
        picked = next;
    }

    async function submit() {
        if (!picked.size || busy) return;
        busy = true;
        try { await onSubmit([...picked]); close(); } finally { busy = false; }
    }
</script>

<div class="dlabsos-dialog-frame am-frame">
    <div class="am-header">
        <span class="am-title">{$t('ui.addMembers.title', { n: picked.size })}</span>
        <Button size="sm" variant="primary" disabled={!picked.size || busy} on:click={submit}>{$t('ui.addMembers.add')}</Button>
        <button class="am-icon-btn" type="button" aria-label={$t('ui.rename.close')} on:click={() => close()}>
            <Icon name="x" size={16} />
        </button>
    </div>
    <Input bind:value={query} placeholder={$t('ui.addMembers.search')} autocomplete="off" />
    <div class="am-list">
        {#if candidates.length === 0}
            <Muted>{$t('ui.addMembers.allIn')}</Muted>
        {:else if filtered.length === 0}
            <Muted>{$t('ui.addMembers.noMatch')}</Muted>
        {:else}
            {#each filtered as c (c.endpoint_id)}
                <label class="am-row" class:on={picked.has(c.endpoint_id)}>
                    <input type="checkbox" checked={picked.has(c.endpoint_id)} on:change={() => toggle(c.endpoint_id)} />
                    <PeerSigil id={c.endpoint_id} variant="peer" size={32} />
                    <span class="am-body">
                        <span class="am-name">{c.name || shortId(c.endpoint_id)}</span>
                        <Muted>{shortId(c.endpoint_id)}</Muted>
                    </span>
                </label>
            {/each}
        {/if}
    </div>
</div>

<style>
    @layer dlabsos.components {
        .am-frame {
            width: 22rem; max-height: 32rem; display: flex; flex-direction: column;
            gap: var(--dlabsos-space-2); padding: var(--dlabsos-space-4);
            background: var(--dlabsos-panel-bg); border: 1px solid var(--dlabsos-panel-border);
            border-radius: var(--dlabsos-radius-lg); box-shadow: var(--dlabsos-shadow-lg); overflow: hidden;
        }
        .am-header { display: flex; align-items: center; gap: var(--dlabsos-space-2); }
        .am-title { flex: 1; font-weight: 700; font-size: 1rem; }
        .am-icon-btn {
            border: none; background: transparent; color: var(--dlabsos-text-muted); cursor: pointer;
            display: grid; place-items: center; padding: 0.25rem; border-radius: var(--dlabsos-radius-full);
        }
        .am-icon-btn:hover { background: var(--dlabsos-surface-soft); color: var(--dlabsos-text); }
        .am-list { display: flex; flex-direction: column; gap: 2px; overflow-y: auto; min-height: 0; }
        .am-row {
            display: flex; align-items: center; gap: var(--dlabsos-space-2); width: 100%;
            padding: var(--dlabsos-space-2); border-radius: var(--dlabsos-radius-md); cursor: pointer;
        }
        .am-row:hover { background: var(--dlabsos-surface-soft); }
        .am-row.on { background: rgb(var(--dlabsos-blue-rgb) / 0.1); }
        .am-body { display: flex; flex-direction: column; min-width: 0; }
        .am-name { font-weight: 600; }
    }
</style>
