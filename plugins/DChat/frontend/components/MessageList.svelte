<script>
    // Thread container: day dividers + MessageBubble list + file drop hint. Holds scrollEl (registered in the view store) + smart auto-scroll (only when the user is at the bottom).
    import { onMount, untrack } from 'svelte';
    import { Muted } from '@dlabsos/ui';
    import MessageBubble from './MessageBubble.svelte';
    import { sysLabel } from '../lib/groupsys.js';
    import { useDchat } from '../context.js';
    import { scopedT } from '@dlabsos/i18n';
    const tt = scopedT('dchat');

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
    aria-label={$tt('ui.list.label')}
>
    {#if chat.messages.length === 0}
        <div class="dcv-thread-empty"><Muted>Belum ada pesan. Sapa duluan 👋 — atau seret file ke sini.</Muted></div>
    {:else}
        {@const t = chat.threadRows(view.chatSearchOpen, view.chatQuery, view.shownCount)}
        {#if t.rows.length === 0}
            <div class="dcv-thread-empty"><Muted>{$tt('ui.list.noMatch', { query: view.chatQuery.trim() })}</Muted></div>
        {:else}
            {#if t.hasOlder}
                <div class="dcv-older">
                    <button type="button" onclick={view.loadOlder}>
                        {$tt('ui.list.older', { n: t.hiddenCount })}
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
    {#if view.dragOver}<div class="dcv-drop-hint">{$tt('ui.list.drop')}</div>{/if}
</div>
