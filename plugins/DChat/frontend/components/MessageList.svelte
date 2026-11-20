<script>
    // Kontainer thread: pemisah hari + daftar MessageBubble + drop-hint file. Pegang scrollEl
    // (daftar ke view store) + auto-scroll cerdas (hanya turun kalau user di bawah).
    import { onMount, untrack } from 'svelte';
    import { Muted } from '@dlabsos/ui';
    import MessageBubble from './MessageBubble.svelte';
    import { sysLabel } from '../lib/groupsys.js';
    import { useDchat } from '../context.js';

    const { chat, view } = useDchat();
    let el = $state();
    onMount(() => view.setScrollEl(el));

    // Runes mode: a legacy afterUpdate never fires for messages arriving from the runes store.
    $effect(() => {
        chat.messages.length;
        chat.messages.at(-1)?.id;
        untrack(() => { if (view.atBottom) view.scrollToBottom(); });
    });

    // Lazy media grows the thread after the initial scroll; load events don't bubble, hence capture.
    function onMediaLoaded() {
        if (view.atBottom) view.scrollToBottom();
    }

    function onDragOver(e) {
        e.preventDefault();
        view.dragOver = true;
    }
</script>

<div
    class="dcv-thread"
    class:drag={view.dragOver}
    bind:this={el}
    onscroll={view.onThreadScroll}
    onloadcapture={onMediaLoaded}
    onloadedmetadatacapture={onMediaLoaded}
    ondragover={onDragOver}
    ondragleave={() => (view.dragOver = false)}
    ondrop={view.onDrop}
    role="log"
    aria-live="polite"
    aria-label="Percakapan"
>
    {#if chat.messages.length === 0}
        <div class="dcv-thread-empty"><Muted>Belum ada pesan. Sapa duluan 👋 — atau seret file ke sini.</Muted></div>
    {:else}
        {@const t = chat.threadRows(view.chatSearchOpen, view.chatQuery, view.shownCount)}
        {#if t.rows.length === 0}
            <div class="dcv-thread-empty"><Muted>Tak ada pesan yang cocok “{view.chatQuery.trim()}”.</Muted></div>
        {:else}
            {#if t.hasOlder}
                <div class="dcv-older">
                    <button type="button" onclick={view.loadOlder}>
                        Muat {t.hiddenCount} pesan lebih lama
                    </button>
                </div>
            {/if}
            {#each t.rows as row (row.id)}
                {#if row.type === 'day'}
                    <div class="dcv-day"><span class="dcv-day-label">{row.label}</span></div>
                {:else if row.m.sys}
                    <div class="dcv-sysmsg">{sysLabel(row.m.sys, row.m.author, chat.myId, chat.senderName)}</div>
                {:else}
                    {@const mine = row.m.author === chat.myId}
                    <MessageBubble {row} {mine} />
                {/if}
            {/each}
        {/if}
    {/if}
    {#if view.dragOver}<div class="dcv-drop-hint">Lepas untuk mengirim file</div>{/if}
</div>
