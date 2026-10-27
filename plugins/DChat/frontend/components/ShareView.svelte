<script>
    import { onMount } from 'svelte';
    import { EmptyState, Icon, Muted, Spinner } from '@dlabsos/ui';
    import { ensureOwnerCatalog, labelFor, ownerOf, ready } from '@dlabsos/kernel/lib/cardRegistry.js';
    import PeerSigil from './PeerSigil.svelte';
    import { cardPreview } from '../lib/card.js';
    import { createShareLedger, parseShare } from '../lib/share.js';
    import { shortId } from '../lib/format.js';
    import { useDchat } from '../context.js';

    let { share, booted = false } = $props();

    const { ctx, hub } = useDchat();
    const t = ctx.t;
    const ledger = createShareLedger();

    let request = $state.raw(null);
    let status = $state('pick');
    let error = $state('');
    let sentTo = $state('');
    let catalogTick = $state(0);

    const targets = $derived(hub.conversations.convList.filter((c) => c.kind === 'direct'));
    const label = $derived.by(() => {
        void catalogTick;
        return request ? cardPreview(request, { labelFor, ownerOf, t: $t }) : '';
    });

    function finish(next) {
        status = next;
        if (!ctx.window?.close) return;
        ctx.ui?.toast?.(next === 'sent' ? $t('share.sentTo', { name: sentTo }) : $t('share.already'));
        ctx.window.close();
    }

    function accept(raw) {
        const next = parseShare(raw);
        // The same request again while it is being sent must not reopen the picker and allow a second send.
        if (next && status === 'sending' && next.nonce === request?.nonce) return;
        request = next;
        error = '';
        sentTo = '';
        if (!request) { status = 'invalid'; return; }
        status = 'pick';
        Promise.all([ready(), ensureOwnerCatalog(request.kind)]).then(() => { catalogTick += 1; }, () => {});
        if (ledger.has(request.nonce)) finish('already');
    }

    async function send(conv) {
        const req = request;
        if (!req || status !== 'pick') return;
        if (ledger.has(req.nonce)) { finish('already'); return; }
        status = 'sending';
        error = '';
        try {
            await hub.conversations.ensureJoined(conv);
            const ok = await hub.conversations.sendCard(conv.peer, { kind: req.kind, ref: req.ref });
            if (!ok) {
                if (req === request) { status = 'pick'; error = $t('share.failed', { error: $t('share.unavailable') }); }
                return;
            }
            ledger.record(req.nonce);
            if (req !== request) return;
            sentTo = conv.title;
            finish('sent');
        } catch (e) {
            if (req !== request) return;
            console.warn('[dchat] share failed', e);
            status = 'pick';
            error = $t('share.failed', { error: $t('share.unavailable') });
        }
    }

    // Accepted on mount, not during init: closing the window while the kernel is still mounting it would tear it down mid-mount.
    onMount(() => {
        accept(share);
        return ctx.window?.onArgs?.((args) => accept(args?.share));
    });
</script>

<div class="dcv-share">
    <header class="dcv-share-head">
        <Icon name="share-2" size={15} />
        <span class="dcv-share-title">{$t('share.title')}</span>
        {#if label}<span class="dcv-share-kind">{label}</span>{/if}
    </header>

    {#if status === 'invalid'}
        <EmptyState icon="circle-alert" title={$t('share.invalid')} description={$t('share.closeHint')} />
    {:else if status === 'sent' || status === 'already'}
        <EmptyState
            icon="check"
            title={status === 'sent' ? $t('share.sent') : $t('share.already')}
            description={(sentTo ? $t('share.sentTo', { name: sentTo }) + ' ' : '') + $t('share.closeHint')}
        />
    {:else if !booted}
        <div class="dcv-share-wait"><Spinner size={14} /> {$t('share.loading')}</div>
    {:else if !targets.length}
        <EmptyState icon="message-circle" title={$t('share.emptyTitle')} description={$t('share.emptyDescription')} />
    {:else}
        <Muted>{$t('share.pick')}</Muted>
        {#if error}<div class="dcv-share-error">{error}</div>{/if}
        <ul class="dcv-share-list">
            {#each targets as conv (conv.id)}
                <li>
                    <button type="button" class="dcv-share-row" disabled={status !== 'pick'} onclick={() => send(conv)}>
                        <PeerSigil id={conv.peer} variant="peer" size={28} />
                        <span class="dcv-share-name">{conv.title}</span>
                        <span class="dcv-share-hex">{shortId(conv.peer)}</span>
                    </button>
                </li>
            {/each}
        </ul>
        {#if status === 'sending'}
            <div class="dcv-share-wait"><Spinner size={14} /> {$t('share.sending')}</div>
        {/if}
    {/if}
</div>

<style>
    .dcv-share {
        display: flex;
        flex-direction: column;
        gap: 10px;
        flex: 1;
        min-width: 0;
        padding: 14px 16px;
        overflow: auto;
    }
    .dcv-share-head {
        display: flex;
        align-items: center;
        gap: 8px;
    }
    .dcv-share-title { font-weight: 600; }
    .dcv-share-kind {
        margin-left: auto;
        font-size: 12px;
        color: var(--dlabsos-text-muted);
    }
    .dcv-share-list {
        list-style: none;
        margin: 0;
        padding: 0;
        display: flex;
        flex-direction: column;
        gap: 2px;
    }
    .dcv-share-row {
        display: flex;
        align-items: center;
        gap: 10px;
        width: 100%;
        padding: 6px 8px;
        border: 0;
        border-radius: var(--dlabsos-radius-md, 10px);
        background: none;
        color: inherit;
        font: inherit;
        text-align: left;
        cursor: pointer;
    }
    .dcv-share-row:hover:not(:disabled) { background: var(--dlabsos-surface-2, transparent); }
    .dcv-share-row:disabled { cursor: default; opacity: 0.6; }
    .dcv-share-name { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
    .dcv-share-hex { font-size: 11px; color: var(--dlabsos-text-muted); font-family: var(--dlabsos-font-mono, monospace); }
    .dcv-share-wait { display: flex; align-items: center; gap: 6px; font-size: 12px; color: var(--dlabsos-text-muted); }
    .dcv-share-error { font-size: 12px; color: var(--dlabsos-danger, #b91c1c); }
</style>
