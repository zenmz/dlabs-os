<script>
    // One editorial message row (not a bubble): sigil gutter + body with a spine. "You vs them" is told apart
    // by gutter and spine side, not bubble color. Domain via chat.*, interaction via view.*.
    import { untrack } from 'svelte';
    import { Icon } from '@dlabsos/ui';
    import MessageStatus from './MessageStatus.svelte';
    import VoiceNote from './VoiceNote.svelte';
    import PeerSigil from './PeerSigil.svelte';
    import PackageOfferCard from './PackageOfferCard.svelte';
    import RegisteredCard from './RegisteredCard.svelte';
    import { isPackageOffer } from '../lib/card.js';
    import { fmtTime } from '../lib/time.js';
    import { locale } from '@dlabsos/i18n';
    import { shortId } from '../lib/format.js';
    import { docPreviewKind, fmtSize, isEmojiOnly } from '../lib/media.js';
    import { useDchat } from '../context.js';

    // Runes mode is needed here: a legacy template does not track `chat.blobStatus()`/`chat.mediaSrc()`,
    // so byte status changes (pending → ready/missing) would never reach the screen.
    let { row, mine = false } = $props(); // row: { type:'msg', id, m, groupStart }

    const { ctx, chat, view } = useDchat();
    const t = ctx.t;
    const m = $derived(row.m);
    // undefined | 'pending' (being pulled) | 'ready' | 'missing' (sender unreachable).
    // 'pending' can last over ten seconds (daemon dial limit), so it gets its own look.
    const blobSt = $derived(chat.blobStatus(m?.file));
    const bytePending = $derived(!!m?.file?.id && !m.file.localUrl && blobSt === 'pending');
    const byteMissing = $derived(!!m?.file?.id && !m.file.localUrl && blobSt === 'missing');
    // File bytes arrive later if the recipient was offline at send time, so they are pulled here.
    // `untrack` is needed: ensureBlob reads and writes the blob status map, so without it this effect would trigger itself.
    $effect(() => {
        const f = m?.file;
        if (!f?.id || f.localUrl) return;
        untrack(() => chat.ensureBlob(m));
    });
</script>

<div class="dcv-msg" class:mine class:group-start={row.groupStart}>
    <div class="dcv-gutter">
        {#if row.groupStart}
            {#if mine}
                <PeerSigil id={chat.myId ?? ''} variant="self" size={32} />
            {:else if chat.selected.kind === 'group'}
                <PeerSigil id={m.author} variant="peer" size={32} />
            {:else}
                <PeerSigil id={chat.selected.peer} variant="peer" size={32} />
            {/if}
        {/if}
    </div>

    <div class="dcv-msg-body">
        {#if row.groupStart}
            <div class="dcv-msg-head">
                <span class="dcv-msg-name">{mine ? $t('ui.bubble.you') : chat.senderName(m.author)}</span>
                <span class="dcv-msg-hex">{shortId(m.author)}</span>
            </div>
        {/if}

        {#if m.origin === 'ai_proxy'}
            <span class="dcv-ai-proxy-badge" title={$t('ui.bubble.aiProxyTitle')}>
                <Icon name="bot" size={11} /> {$t('ui.bubble.aiProxy')}
            </span>
        {/if}

        {#if m.replyTo}
            {@const quote = chat.resolveQuote(m.replyTo, view.decodeMentions)}
            <div class="dcv-quote">
                <span class="dcv-quote-name">{quote.name}</span>
                <span class="dcv-quote-text">{quote.text ?? $t('ui.bubble.quoteMissing')}</span>
            </div>
        {/if}

        {#if m.deleted}
            <span class="dcv-text dcv-deleted" dir="auto">
                <Icon name="trash-2" size={13} />
                {m.deleted.by && m.deleted.by !== m.author ? $t('ui.bubble.deletedBy', { name: chat.senderName(m.deleted.by) }) : $t('ui.bubble.deleted')}
            </span>
        {:else if m.card && isPackageOffer(m.card.kind)}
            <PackageOfferCard jobId={m.card.ref} />
        {:else if m.card}
            <RegisteredCard card={m.card} peer={m.author} />
        {:else if m.invite}
            <div class="dcv-invite">
                <div class="dcv-invite-head"><Icon name="users" size={13} /> {$t('ui.bubble.inviteHead')}</div>
                <div class="dcv-invite-title">{m.invite.title}</div>
                <div class="dcv-invite-sub">{$t('ui.bubble.nodes', { n: m.invite.members.length })}</div>
                {#if chat.groups.some((g) => g.topic === m.invite.topic)}
                    <div class="dcv-invite-joined">{$t('ui.bubble.joined')}</div>
                {:else if mine}
                    <div class="dcv-invite-sub">{$t('ui.bubble.inviteSent')}</div>
                {:else}
                    <button class="dcv-invite-btn" on:click={() => view.acceptInvite(m.invite, m.author)}>{$t('ui.bubble.join')}</button>
                {/if}
            </div>
        {:else if (bytePending || byteMissing) && (m.file.voice || m.file.media)}
            <!-- Bytes not here yet. The retry button shows only when the sender is unreachable, not while bytes are still being pulled. -->
            <span class="dcv-file" class:menunggu-byte={bytePending}>
                <Icon name={m.file.voice ? 'mic' : m.file.media === 'video' ? 'video' : 'file'} size={15} />
                <span class="dcv-file-link" title={bytePending ? $t('ui.bubble.pulling') : $t('ui.bubble.notArrived')}>{m.file.voice ? $t('ui.bubble.voice') : m.file.name}</span>
                {#if bytePending}
                    <span class="dcv-file-wait">{$t('ui.bubble.pullingFile')}</span>
                {:else}
                    <button type="button" class="dcv-file-retry" on:click={() => chat.retryBlob(m)} title={$t('ui.bubble.retryTitle')}>{$t('ui.bubble.retry')}</button>
                {/if}
            </span>
        {:else if m.file && m.file.voice}
            <VoiceNote src={chat.mediaSrc(m.file)} durationMs={m.file.durationMs} {mine} />
        {:else if m.file && m.file.media}
            <button class="dcv-media" type="button" on:click={() => view.openViewer(m)} title={m.file.name}>
                {#if m.file.media === 'video'}
                    <!-- svelte-ignore a11y-media-has-caption -->
                    <video class="dcv-media-el" src={chat.mediaSrc(m.file)} preload="metadata" muted playsinline></video>
                    <span class="dcv-media-play"><Icon name="play" size={20} /></span>
                {:else}
                    <img class="dcv-media-el" src={chat.mediaSrc(m.file)} alt={m.file.name} loading="lazy" />
                {/if}
            </button>
        {:else if m.file}
            <span class="dcv-file" class:menunggu-byte={bytePending}>
                <Icon name="file" size={15} />
                {#if docPreviewKind(m.file.name) && (m.file.localUrl || (m.file.id && !bytePending && !byteMissing))}
                    <button type="button" class="dcv-file-link dcv-file-open" on:click={() => view.openDocument(m)} title={$t('doc.open')}>{m.file.name}</button>
                    <a href={chat.mediaSrc(m.file)} download={m.file.name} class="dcv-file-dl" title={$t('doc.download')} aria-label={$t('doc.download')}><Icon name="download" size={14} /></a>
                {:else if m.file.id && !bytePending && !byteMissing}
                    <a href={chat.mediaSrc(m.file)} download={m.file.name} class="dcv-file-link">{m.file.name}</a>
                {:else if bytePending}
                    <!-- Do not offer a download that is sure to 404 while bytes are still being pulled. -->
                    <span class="dcv-file-link" title={$t('ui.bubble.pulling')}>{m.file.name}</span>
                    <span class="dcv-file-wait">{$t('ui.bubble.pullingFile')}</span>
                {:else if m.file.id}
                    <span class="dcv-file-link" title={$t('ui.bubble.notArrived')}>{m.file.name}</span>
                    <button type="button" class="dcv-file-retry" on:click={() => chat.retryBlob(m)} title={$t('ui.bubble.retryTitle')}>{$t('ui.bubble.retry')}</button>
                {:else}
                    <span>{m.file.name}</span>
                {/if}
                <span class="dcv-file-size">{fmtSize(m.file.size)}</span>
            </span>
        {:else if m.locked}
            <!-- No key opens this message, usually because we were removed and the group key was rotated. -->
            <span class="dcv-text dcv-terkunci" dir="auto">
                <Icon name="lock" size={13} /> {$t('ui.bubble.locked')}
            </span>
        {:else}
            <span class="dcv-text" class:jumbo={isEmojiOnly(m.text)} dir="auto">{#each view.renderMentionParts(m.text) as p}{#if p.t === 'mention'}<span class="dcv-mention" class:me={p.me}>@{p.all ? $t('ui.bubble.mentionAll') : chat.senderName(p.id)}</span>{:else}{p.v}{/if}{/each}</span>
        {/if}

        <span class="dcv-meta">
            {#if m.edited && !m.deleted}<span class="dcv-edited">{$t('ui.bubble.edited')}</span>{/if}
            <span class="dcv-time">{fmtTime(m.sent_at)}</span>
            {#if chat.selected.kind === 'group' && mine && m.server_ts}
                <button class="dcv-readratio" on:click|stopPropagation={() => view.toggleReaders(m.id)} title={$t('ui.bubble.msgInfo')}>
                    {$t('ui.bubble.readRatio', { read: m.readBy?.size ?? 0, total: chat.selected.members.length - 1 })}
                </button>
            {/if}
            {#if mine && m.status}
                <MessageStatus status={m.status} peerName={chat.selected?.kind === 'direct' ? chat.selected.title : ''} onRetry={() => chat.retry(m)} />
            {/if}
        </span>

        {#if view.readersFor === m.id}
            {@const info = chat.messageInfo(m)}
            <div class="dcv-readers">
                <div class="dcv-readers-head">{$t('ui.bubble.readBy')}</div>
                {#each info.read as r (r.id)}
                    <div class="dcv-reader read"><Icon name="check-check" size={13} /><span>{r.name}</span></div>
                {:else}
                    <div class="dcv-reader dcv-reader-none">{$t('ui.bubble.none')}</div>
                {/each}
                <div class="dcv-readers-head">{$t('ui.bubble.deliveredTo')}</div>
                {#each info.delivered as r (r.id)}
                    <div class="dcv-reader"><Icon name="check-check" size={13} /><span>{r.name}</span></div>
                {:else}
                    <div class="dcv-reader dcv-reader-none">{info.read.length ? $t('ui.bubble.allRead') : $t('ui.bubble.none')}</div>
                {/each}
                {#if info.pending.length}
                    <div class="dcv-readers-head">{$t('ui.bubble.notDelivered')}</div>
                    {#each info.pending as r (r.id)}
                        <div class="dcv-reader"><Icon name="clock" size={13} /><span>{r.name}</span></div>
                    {/each}
                {/if}
            </div>
        {/if}

        {#if chat.reactionChips(m).length}
            <div class="dcv-reactions">
                {#each chat.reactionChips(m) as chip (chip.emoji)}
                    <button class="dcv-react-chip" class:mine={chip.byMe} on:click={() => chat.toggleReaction(m, chip.emoji)} title={chip.byMe ? $t('ui.bubble.reactMine') : $t('ui.bubble.reaction')}>
                        <span class="dcv-react-emoji">{chip.emoji}</span><span class="dcv-react-count">{chip.count}</span>
                    </button>
                {/each}
            </div>
        {/if}

        {#if view.reactBarFor === m.id}
            <div class="dcv-react-bar">
                {#each view.QUICK_REACTIONS as emoji}
                    <button class="dcv-react-pick" on:click={() => view.reactAndClose(m, emoji)} aria-label={$t('ui.bubble.reactWith', { emoji })}>{emoji}</button>
                {/each}
            </div>
        {/if}
    </div>

    <div class="dcv-row-hover">
        {#if !m.deleted}
            <button class="dcv-msg-act" title={$t('ui.bubble.reaction')} aria-label={$t('ui.bubble.reaction')} on:click={() => view.toggleReactBar(m.id)}>
                <Icon name="smile" size={13} />
            </button>
        {/if}
        {#if !m.deleted && !m.file && !m.invite && !m.card}
            <button class="dcv-msg-act" title={$t('ui.bubble.reply')} aria-label={$t('ui.bubble.reply')} on:click={() => view.startReply(m)}>
                <Icon name="chevron-left" size={13} />
            </button>
        {/if}
        {#if view.canForward(m)}
            <button class="dcv-msg-act" title={$t('ui.bubble.forward')} aria-label={$t('ui.bubble.forward')} on:click={() => view.openForwardDialog(m)}>
                <Icon name="forward" size={13} />
            </button>
        {/if}
        {#if mine && !m.deleted && !m.file && !m.invite && !m.card}
            <button class="dcv-msg-act" title={$t('ui.bubble.edit')} aria-label={$t('ui.bubble.edit')} on:click={() => view.startEdit(m)}>
                <Icon name="pencil" size={13} />
            </button>
        {/if}
        {#if view.canDelete(m)}
            <button class="dcv-msg-act" title={$t('ui.bubble.deleteForEveryone')} aria-label={$t('ui.bubble.deleteForEveryone')} on:click={() => view.deleteForEveryone(m)}>
                <Icon name="trash-2" size={13} />
            </button>
        {/if}
    </div>
</div>
