<script>
    // Composer: bar konteks balas/edit + footer berbingkai (emoji pop, menu mention, bar rekam,
    // attach/emoji/textarea/mic-atau-send). Bukan pil WA — input berbingkai, fokus = glow aurora,
    // tombol kirim ber-fill aurora. State draft/mention/rekam di view store; kirim = view.sendMsg.
    import { Textarea, Icon } from '@dlabsos/ui';
    import EmojiPicker from './EmojiPicker.svelte';
    import { senderHue } from '../lib/format.js';
    import { useDchat } from '../context.js';

    const { chat, view } = useDchat();
    // fileInput LOKAL: elemen dibuat/dihancurkan oleh {#if} (direct↔group), ref ikut siklus hidupnya.
    let fileInputEl;
</script>

{#if chat.selected.kind === 'direct' && chat.contactStatus(chat.selected.peer) === 'no_key'}
    <!-- Petunjuk INLINE, bukan toast: keadaan ini bisa bertahan menit-menitan (kunci peer
         ter-sync lewat contact-sync tick), jadi toast berulang cuma jadi kebisingan. Pesan
         tetap boleh diketik & dikirim — perilaku antrenya tak berubah, cuma berhenti
         dijanjikan sampai. -->
    <div class="dcv-context-bar is-warn">
        <Icon name="alert-triangle" size={14} />
        <div class="dcv-context-info">
            <span class="dcv-context-name">Belum bisa kirim ke peer ini</span>
            <span class="dcv-context-text">Kunci identitas peer belum sinkron — pesan akan tertahan di antrean sampai ia terjangkau.</span>
        </div>
    </div>
{/if}
{#if view.replyingTo}
    <div class="dcv-context-bar">
        <Icon name="chevron-left" size={14} />
        <div class="dcv-context-info">
            <span class="dcv-context-name">Balas {chat.senderName(view.replyingTo.author)}</span>
            <span class="dcv-context-text">{view.replyingTo.file ? '📎 ' + (view.replyingTo.file.name || 'Berkas') : view.replyingTo.text}</span>
        </div>
        <button class="dcv-context-close" title="Batal" aria-label="Batal balas" on:click={view.cancelReply}><Icon name="x" size={14} /></button>
    </div>
{:else if view.editingMsg}
    <div class="dcv-context-bar is-edit">
        <Icon name="pencil" size={14} />
        <div class="dcv-context-info"><span class="dcv-context-name">Edit pesan</span></div>
        <button class="dcv-context-close" title="Batal" aria-label="Batal edit" on:click={view.cancelEdit}><Icon name="x" size={14} /></button>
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
            <span class="dcv-rec-label">Merekam pesan suara…</span>
            <span class="dcv-rec-spacer"></span>
            <button class="dcv-rec-btn cancel" on:click={view.cancelRecording} title="Batalkan" aria-label="Batalkan rekaman">
                <Icon name="trash-2" size={16} />
            </button>
            <button class="dcv-rec-btn send" on:click={view.finishRecording} title="Kirim" aria-label="Kirim rekaman">
                <Icon name="send" size={16} />
            </button>
        </div>
    {:else}
        <div class="dcv-inputbar">
            {#if chat.selected.kind === 'direct' && !view.editingMsg}
                <input type="file" bind:this={fileInputEl} on:change={(e) => { view.doSendFile(e.target.files?.[0]); e.target.value = ''; }} hidden />
                <button class="dcv-cbtn" on:click={() => fileInputEl?.click()} disabled={view.uploading} title="Kirim file" aria-label="Kirim file">
                    <Icon name={view.uploading ? 'loader' : 'paperclip'} size={18} />
                </button>
            {/if}
            <button class="dcv-cbtn" on:click={() => (view.emojiOpen = !view.emojiOpen)} title="Emoji" aria-label="Emoji">
                <Icon name="smile" size={18} />
            </button>
            <Textarea bind:value={view.draft} rows={1} placeholder={view.editingMsg ? 'Edit pesan…' : 'Tulis pesan… (Enter kirim)'} on:keydown={view.onComposerKey} on:input={view.onComposerInput} />
            {#if chat.selected.kind === 'direct' && !view.editingMsg && !view.draft.trim()}
                <button class="dcv-cbtn mic" on:click={view.startRecording} disabled={view.uploading} title="Rekam pesan suara" aria-label="Rekam pesan suara">
                    <Icon name="mic" size={18} />
                </button>
            {:else}
                <button class="dcv-cbtn send" on:click={view.sendMsg} disabled={!view.draft.trim()} title={view.editingMsg ? 'Simpan' : 'Kirim'} aria-label={view.editingMsg ? 'Simpan' : 'Kirim'}>
                    <Icon name={view.editingMsg ? 'check' : 'send'} size={18} />
                </button>
            {/if}
        </div>
    {/if}
</footer>
