<script>
    // Composer: reply/edit context bar + framed footer (emoji pop, mention menu, record bar, attach/emoji/textarea/mic-or-send).
    // Draft/mention/record state lives in the view store; send = view.sendMsg.
    import { Textarea, Icon } from '@dlabsos/ui';
    import EmojiPicker from './EmojiPicker.svelte';
    import { senderHue } from '../lib/format.js';
    import { useDchat } from '../context.js';

    const { ctx, chat, view } = useDchat();
    const t = ctx.t;
    // LOCAL fileInput: the element is created/destroyed by {#if} (direct↔group), so the ref follows its lifecycle.
    let fileInputEl;
</script>

{#if chat.selected.kind === 'direct' && chat.contactStatus(chat.selected.peer) === 'no_key'}
    <!-- INLINE hint, not a toast: this state can last minutes (peer key syncs on the contact-sync tick), so repeated toasts would be noise. Typing and sending still work; only the delivery promise stops. -->
    <div class="dcv-context-bar is-warn">
        <Icon name="alert-triangle" size={14} />
        <div class="dcv-context-info">
            <span class="dcv-context-name">{$t('ui.composer.cantSend')}</span>
            <span class="dcv-context-text">{$t('ui.composer.cantSendText')}</span>
        </div>
    </div>
{/if}
{#if view.replyingTo}
    <div class="dcv-context-bar">
        <Icon name="chevron-left" size={14} />
        <div class="dcv-context-info">
            <span class="dcv-context-name">{$t('ui.composer.reply', { name: chat.senderName(view.replyingTo.author) })}</span>
            <span class="dcv-context-text">{view.replyingTo.file ? '📎 ' + (view.replyingTo.file.name || $t('ui.composer.file')) : view.replyingTo.text}</span>
        </div>
        <button class="dcv-context-close" title={$t('ui.composer.cancel')} aria-label={$t('ui.composer.cancelReply')} on:click={view.cancelReply}><Icon name="x" size={14} /></button>
    </div>
{:else if view.editingMsg}
    <div class="dcv-context-bar is-edit">
        <Icon name="pencil" size={14} />
        <div class="dcv-context-info"><span class="dcv-context-name">{$t('ui.composer.editMsg')}</span></div>
        <button class="dcv-context-close" title={$t('ui.composer.cancel')} aria-label={$t('ui.composer.cancelEdit')} on:click={view.cancelEdit}><Icon name="x" size={14} /></button>
    </div>
{/if}

<footer class="dcv-composer">
    {#if view.emojiOpen}
        <div class="dcv-emoji-pop">
            <EmojiPicker on:pick={(e) => view.addEmoji(e.detail)} />
        </div>
    {/if}
    {#if view.mentionOpen}
        {@const cands = chat.mentionCandidatesFor(view.mentionQuery)}
        {#if cands.length}
            <div class="dcv-mention-pop" role="listbox">
                {#each cands as c, i (c.id)}
                    <button
                        type="button"
                        class="dcv-mention-item"
                        class:active={i === view.mentionIndex}
                        role="option"
                        aria-selected={i === view.mentionIndex}
                        on:mousedown|preventDefault={() => view.pickMention(c)}
                        on:mouseenter={() => (view.mentionIndex = i)}
                    >
                        <span class="dcv-mention-dot" style="background: hsl({senderHue(c.id)} 60% 55%)"></span>
                        {c.name}
                    </button>
                {/each}
            </div>
        {/if}
    {/if}

    {#if view.recording}
        <div class="dcv-rec">
            <span class="dcv-rec-dot"></span>
            <span class="dcv-rec-time">{Math.floor(view.recSeconds / 60)}:{String(view.recSeconds % 60).padStart(2, '0')}</span>
            <span class="dcv-rec-label">{$t('ui.composer.recording')}</span>
            <span class="dcv-rec-spacer"></span>
            <button class="dcv-rec-btn cancel" on:click={view.cancelRecording} title={$t('ui.composer.discard')} aria-label={$t('ui.composer.discardRec')}>
                <Icon name="trash-2" size={16} />
            </button>
            <button class="dcv-rec-btn send" on:click={view.finishRecording} title={$t('ui.composer.send')} aria-label={$t('ui.composer.sendRec')}>
                <Icon name="send" size={16} />
            </button>
        </div>
    {:else}
        <div class="dcv-inputbar">
            {#if chat.selected.kind === 'direct' && !view.editingMsg}
                <input type="file" bind:this={fileInputEl} on:change={(e) => { view.doSendFile(e.target.files?.[0]); e.target.value = ''; }} hidden />
                <button class="dcv-cbtn" on:click={() => fileInputEl?.click()} disabled={view.uploading} title={$t('ui.composer.sendFile')} aria-label={$t('ui.composer.sendFile')}>
                    <Icon name={view.uploading ? 'loader' : 'paperclip'} size={18} />
                </button>
            {/if}
            <button class="dcv-cbtn" on:click={() => (view.emojiOpen = !view.emojiOpen)} title="Emoji" aria-label="Emoji">
                <Icon name="smile" size={18} />
            </button>
            <Textarea bind:value={view.draft} rows={1} placeholder={view.editingMsg ? $t('ui.composer.editPlaceholder') : $t('ui.composer.placeholder')} on:keydown={view.onComposerKey} on:input={view.onComposerInput} />
            {#if chat.selected.kind === 'direct' && !view.editingMsg && !view.draft.trim()}
                <button class="dcv-cbtn mic" on:click={view.startRecording} disabled={view.uploading} title={$t('ui.composer.record')} aria-label={$t('ui.composer.record')}>
                    <Icon name="mic" size={18} />
                </button>
            {:else}
                <button class="dcv-cbtn send" on:click={view.sendMsg} disabled={!view.draft.trim()} title={view.editingMsg ? $t('ui.composer.save') : $t('ui.composer.send')} aria-label={view.editingMsg ? $t('ui.composer.save') : $t('ui.composer.send')}>
                    <Icon name={view.editingMsg ? 'check' : 'send'} size={18} />
                </button>
            {/if}
        </div>
    {/if}
</footer>
