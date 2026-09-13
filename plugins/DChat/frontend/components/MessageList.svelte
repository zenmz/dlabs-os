<script>
    // Kontainer thread: pemisah hari + daftar MessageBubble + drop-hint file. Pegang scrollEl
    // (daftar ke view store) + auto-scroll cerdas (hanya turun kalau user di bawah).
    import { onMount, afterUpdate } from 'svelte';
    import { Muted } from '@dlabsos/ui';
    import MessageBubble from './MessageBubble.svelte';
    import { useDchat } from '../context.js';

    const { chat, view } = useDchat();
    let el;
    onMount(() => view.setScrollEl(el));
    afterUpdate(() => { if (view.atBottom) view.scrollToBottom(); });
</script>

<div
    class="dcv-thread"
    class:drag={view.dragOver}
    bind:this={el}
    on:scroll={view.onThreadScroll}
    on:dragover|preventDefault={() => (view.dragOver = chat.selected.kind === 'direct')}
    on:dragleave={() => (view.dragOver = false)}
    on:drop={view.onDrop}
    role="log"
    aria-live="polite"
    aria-label="Percakapan"
>
    {#if chat.messages.length === 0}
        <div class="dcv-thread-empty"><Muted>Belum ada pesan. Sapa duluan 👋{chat.selected.kind === 'direct' ? ' — atau seret file ke sini.' : ''}</Muted></div>
    {:else}
        {@const t = chat.threadRows(view.chatSearchOpen, view.chatQuery, view.shownCount)}
        {#if t.rows.length === 0}
            <div class="dcv-thread-empty"><Muted>Tak ada pesan yang cocok “{view.chatQuery.trim()}”.</Muted></div>
        {:else}
            {#if t.hasOlder}
                <div class="dcv-older">
                    <button type="button" on:click={view.loadOlder}>
                        Muat {t.hiddenCount} pesan lebih lama
                    </button>
                </div>
            {/if}
            {#each t.rows as row (row.id)}
                {#if row.type === 'day'}
                    <div class="dcv-day"><span class="dcv-day-label">{row.label}</span></div>
                {:else}
                    {@const mine = row.m.author === chat.myId}
                    <MessageBubble {row} {mine} />
                {/if}
            {/each}
        {/if}
    {/if}
    {#if view.dragOver}<div class="dcv-drop-hint">Lepas untuk mengirim file</div>{/if}
</div>
