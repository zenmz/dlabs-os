<!--
  MessageBubble — satu pesan transkrip bergaya bubble (penampil arsip chat, log
  percakapan). `direction` in|out; `sender` nama pengirim (tampil bila `showSender`),
  warnanya diturunkan stabil dari nama ke palet token; `text` isi (pre-wrap) atau slot
  `text` untuk isi kaya (mis. sorotan pencarian); slot default untuk lampiran di atas
  teks; `quote` = { sender, text } balasan; `time` + `status` sent|delivered|read;
  `query` menyorot kata yang dicari di `text` lewat <mark> (tanpa {@html});
  `highlight` menandai pesan yang dituju (lompat ke pesan). @dlabsos/ui.
-->
<script>
    import Icon from '../primitives/Icon.svelte';
    import { splitHighlight } from '../../../lib/highlight.js';

    export let direction = 'in'; // 'in' | 'out'
    export let sender = '';
    export let showSender = false;
    export let text = '';
    export let quote = null;
    export let time = '';
    export let status = null; // null | 'sent' | 'delivered' | 'read'
    export let highlight = false;
    export let query = '';
    let klass = '';
    export { klass as class };

    const TONES = ['blue', 'green', 'purple', 'orange', 'warn', 'danger'];

    function toneOf(name) {
        let hash = 0;
        for (let i = 0; i < (name || '').length; i++) hash = (hash * 31 + name.charCodeAt(i)) | 0;
        return TONES[Math.abs(hash) % TONES.length];
    }

    $: tone = toneOf(sender);
    $: textParts = splitHighlight(text, query);
</script>

<div class="dlabsos-msg {klass}" class:is-out={direction === 'out'} class:is-highlight={highlight} {...$$restProps}>
    <div class="dlabsos-msg-bubble">
        {#if showSender && sender}
            <span class="dlabsos-msg-sender" style="color:var(--dlabsos-{tone})">{sender}</span>
        {/if}
        {#if quote && (quote.text || quote.sender)}
            <div class="dlabsos-msg-quote">
                {#if quote.sender}<span class="dlabsos-msg-quote-sender">{quote.sender}</span>{/if}
                <span class="dlabsos-msg-quote-text">{quote.text}</span>
            </div>
        {/if}
        {#if $$slots.default}<div class="dlabsos-msg-attachment"><slot /></div>{/if}
        {#if $$slots.text}
            <div class="dlabsos-msg-text"><slot name="text" /></div>
        {:else if text}
            <div class="dlabsos-msg-text">{#each textParts as part}{#if part.match}<mark>{part.text}</mark>{:else}{part.text}{/if}{/each}</div>
        {/if}
        {#if time || status}
            <div class="dlabsos-msg-meta">
                {#if time}<span>{time}</span>{/if}
                {#if status}
                    <span class="dlabsos-msg-status" class:is-read={status === 'read'}>
                        <Icon name={status === 'sent' ? 'check' : 'check-check'} size={12} />
                    </span>
                {/if}
            </div>
        {/if}
    </div>
</div>

<style>
    @layer dlabsos.components {
    .dlabsos-msg {
        display: flex;
        justify-content: flex-start;
        padding: 0.125rem var(--dlabsos-space-3);
    }
    .dlabsos-msg.is-out { justify-content: flex-end; }
    .dlabsos-msg-bubble {
        display: flex;
        flex-direction: column;
        gap: var(--dlabsos-space-1);
        max-width: min(36rem, 78%);
        min-width: 0;
        padding: var(--dlabsos-space-2) var(--dlabsos-space-3);
        border-radius: var(--dlabsos-radius-lg);
        border-top-left-radius: var(--dlabsos-radius-sm);
        background: var(--dlabsos-panel-bg-solid);
        border: 1px solid var(--dlabsos-panel-border);
        color: var(--dlabsos-text);
        font-size: var(--dlabsos-fs-sm);
        box-shadow: var(--dlabsos-shadow-sm);
        transition: box-shadow 0.2s ease;
    }
    .dlabsos-msg.is-out .dlabsos-msg-bubble {
        border-top-left-radius: var(--dlabsos-radius-lg);
        border-top-right-radius: var(--dlabsos-radius-sm);
        background: rgb(var(--dlabsos-blue-rgb) / 0.12);
        border-color: rgb(var(--dlabsos-blue-rgb) / 0.25);
    }
    .dlabsos-msg.is-highlight .dlabsos-msg-bubble {
        box-shadow: 0 0 0 2px var(--dlabsos-warn);
    }
    .dlabsos-msg-sender {
        font-size: var(--dlabsos-fs-xs);
        font-weight: var(--dlabsos-fw-semibold);
    }
    .dlabsos-msg-quote {
        display: flex;
        flex-direction: column;
        gap: 0.125rem;
        padding: var(--dlabsos-space-1) var(--dlabsos-space-2);
        border-left: 3px solid var(--dlabsos-blue);
        border-radius: var(--dlabsos-radius-sm);
        background: var(--dlabsos-panel-bg-muted);
        font-size: var(--dlabsos-fs-xs);
        min-width: 0;
    }
    .dlabsos-msg-quote-sender { font-weight: var(--dlabsos-fw-semibold); color: var(--dlabsos-blue); }
    .dlabsos-msg-quote-text {
        color: var(--dlabsos-text-muted);
        overflow: hidden;
        display: -webkit-box;
        -webkit-line-clamp: 3;
        line-clamp: 3;
        -webkit-box-orient: vertical;
    }
    .dlabsos-msg-attachment { min-width: 0; }
    .dlabsos-msg-text {
        white-space: pre-wrap;
        overflow-wrap: anywhere;
        line-height: 1.45;
    }
    .dlabsos-msg-text mark {
        background: rgb(var(--dlabsos-warn-rgb) / 0.35);
        color: inherit;
        border-radius: 0.125rem;
    }
    .dlabsos-msg-meta {
        display: flex;
        align-items: center;
        justify-content: flex-end;
        gap: var(--dlabsos-space-1);
        font-size: var(--dlabsos-fs-xs);
        color: var(--dlabsos-text-dim);
    }
    .dlabsos-msg-status { display: inline-flex; }
    .dlabsos-msg-status.is-read { color: var(--dlabsos-blue); }
    }
</style>
