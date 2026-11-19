<script>
    // Satu baris pesan EDITORIAL (bukan bubble): gutter sigil (identitas mesh) + body dengan spine.
    // "Kamu vs dia" = sisi gutter + spine aurora, BUKAN warna gelembung kiri-kanan. Semua cabang
    // dipertahankan: head identitas, badge ai_proxy, kutipan, undangan, voice, media, file,
    // teks+mention, meta+status, popover pembaca, chip reaksi. Domain via chat.*, interaksi via view.*.
    import { untrack } from 'svelte';
    import { Icon } from '@dlabsos/ui';
    import MessageStatus from './MessageStatus.svelte';
    import VoiceNote from './VoiceNote.svelte';
    import PeerSigil from './PeerSigil.svelte';
    import PackageOfferCard from './PackageOfferCard.svelte';
    import RegisteredCard from './RegisteredCard.svelte';
    import { isPackageOffer } from '../lib/card.js';
    import { fmtTime } from '../lib/time.js';
    import { shortId } from '../lib/format.js';
    import { docPreviewKind, fmtSize, isEmojiOnly } from '../lib/media.js';
    import { useDchat } from '../context.js';

    // RUNES mode (bukan `export let`/`$:`) — WAJIB di komponen ini. Sebagai komponen legacy,
    // template-nya tak ikut melacak `chat.blobStatus()`/`chat.mediaSrc()`: status byte yang
    // berubah (pending → ready/missing) tak pernah sampai ke layar, jadi placeholder
    // "menunggu pengirim" tak pernah muncul dan cache-bust `?v=r` tak pernah terpasang.
    let { row, mine = false } = $props(); // row: { type:'msg', id, m, groupStart }

    const { ctx, chat, view } = useDchat();
    const t = ctx.t;
    const m = $derived(row.m);
    // undefined | 'pending' (sedang ditarik) | 'ready' | 'missing' (pengirim tak terjangkau).
    // 'pending' bisa berlangsung sampai belasan detik (batas dial daemon), jadi ia PERLU
    // tampilannya sendiri — sebelum ini pending dirender sama seperti ready: gambar rusak,
    // voice memutar 404, tautan unduh yang pasti gagal.
    const blobSt = $derived(chat.blobStatus(m?.file));
    const bytePending = $derived(!!m?.file?.id && !m.file.localUrl && blobSt === 'pending');
    const byteMissing = $derived(!!m?.file?.id && !m.file.localUrl && blobSt === 'missing');
    // Byte file datang belakangan kalau penerima offline saat kirim → pastikan byte ditarik.
    // `untrack` WAJIB: ensureBlob membaca DAN menulis peta status blob, jadi tanpa ini efek
    // ini melacak tulisannya sendiri → tarik-ulang tanpa henti. Pemicunya cukup `m` berubah.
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
                <span class="dcv-msg-name">{mine ? 'Kamu' : chat.senderName(m.author)}</span>
                <span class="dcv-msg-hex">{shortId(m.author)}</span>
            </div>
        {/if}

        {#if m.origin === 'ai_proxy'}
            <span class="dcv-ai-proxy-badge" title="Dibalas otomatis oleh asisten AI, bukan diketik langsung">
                <Icon name="bot" size={11} /> dibalas asisten
            </span>
        {/if}

        {#if m.replyTo}
            {@const quote = chat.resolveQuote(m.replyTo, view.decodeMentions)}
            <div class="dcv-quote">
                <span class="dcv-quote-name">{quote.name}</span>
                <span class="dcv-quote-text">{quote.text ?? 'pesan tak ditemukan'}</span>
            </div>
        {/if}

        {#if m.card && isPackageOffer(m.card.kind)}
            <PackageOfferCard jobId={m.card.ref} />
        {:else if m.card}
            <RegisteredCard card={m.card} peer={m.author} />
        {:else if m.invite}
            <div class="dcv-invite">
                <div class="dcv-invite-head"><Icon name="users" size={13} /> Undangan grup</div>
                <div class="dcv-invite-title">{m.invite.title}</div>
                <div class="dcv-invite-sub">{m.invite.members.length} node</div>
                {#if chat.groups.some((g) => g.topic === m.invite.topic)}
                    <div class="dcv-invite-joined">✓ Sudah bergabung</div>
                {:else if mine}
                    <div class="dcv-invite-sub">Undangan terkirim</div>
                {:else}
                    <button class="dcv-invite-btn" on:click={() => view.acceptInvite(m.invite)}>Gabung</button>
                {/if}
            </div>
        {:else if (bytePending || byteMissing) && (m.file.voice || m.file.media)}
            <!-- Byte belum sampai: media/voice tanpa src cuma jadi kotak rusak diam-diam —
                 tampilkan keadaan sebenarnya. Saat masih DITARIK jangan tawarkan "coba lagi"
                 (sudah jalan); saat pengirim tak terjangkau barulah beri jalan keluar. -->
            <span class="dcv-file" class:menunggu-byte={bytePending}>
                <Icon name={m.file.voice ? 'mic' : m.file.media === 'video' ? 'video' : 'file'} size={15} />
                <span class="dcv-file-link" title={bytePending ? 'Byte sedang ditarik dari pengirim' : 'Byte belum sampai — pengirim mungkin sedang offline'}>{m.file.voice ? 'Pesan suara' : m.file.name}</span>
                {#if bytePending}
                    <span class="dcv-file-wait">menarik berkas…</span>
                {:else}
                    <button type="button" class="dcv-file-retry" on:click={() => chat.retryBlob(m)} title="Coba tarik ulang dari pengirim">menunggu pengirim · coba lagi</button>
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
                    <!-- Jangan tawarkan unduhan yang pasti 404 selagi byte-nya masih ditarik. -->
                    <span class="dcv-file-link" title="Byte sedang ditarik dari pengirim">{m.file.name}</span>
                    <span class="dcv-file-wait">menarik berkas…</span>
                {:else if m.file.id}
                    <span class="dcv-file-link" title="Byte belum sampai — pengirim mungkin sedang offline">{m.file.name}</span>
                    <button type="button" class="dcv-file-retry" on:click={() => chat.retryBlob(m)} title="Coba tarik ulang dari pengirim">menunggu pengirim · coba lagi</button>
                {:else}
                    <span>{m.file.name}</span>
                {/if}
                <span class="dcv-file-size">{fmtSize(m.file.size)}</span>
            </span>
        {:else if m.locked}
            <!-- Tak ada kunci yang membuka pesan ini — lazimnya karena kita sudah dikeluarkan
                 dari grup lalu kuncinya dirotasi. Dulu barisnya tampil KOSONG (isi ciphertext
                 tak punya field `text`), jadi pembaca melihat pesan hampa tanpa sebab. -->
            <span class="dcv-text dcv-terkunci" dir="auto">
                <Icon name="lock" size={13} /> Pesan ini tak bisa dibaca — kuncinya bukan milikmu.
            </span>
        {:else}
            <span class="dcv-text" class:jumbo={isEmojiOnly(m.text)} dir="auto">{#each view.renderMentionParts(m.text) as p}{#if p.t === 'mention'}<span class="dcv-mention" class:me={p.me}>@{chat.senderName(p.id)}</span>{:else}{p.v}{/if}{/each}</span>
        {/if}

        <span class="dcv-meta">
            {#if m.edited}<span class="dcv-edited">diedit</span>{/if}
            <span class="dcv-time">{fmtTime(m.sent_at)}</span>
            {#if chat.selected.kind === 'group' && mine && m.server_ts && m.readBy?.size}
                <button class="dcv-readratio" on:click|stopPropagation={() => view.toggleReaders(m.id)} title="Siapa yang sudah baca">
                    {m.readBy.size}/{chat.selected.members.length - 1} baca
                </button>
            {/if}
            {#if mine && m.status}
                <MessageStatus status={m.status} onRetry={() => chat.retry(m)} />
            {/if}
        </span>

        {#if view.readersFor === m.id}
            <div class="dcv-readers">
                {#each chat.readerRows(m) as r (r.id)}
                    <div class="dcv-reader" class:read={r.read}>
                        <Icon name={r.read ? 'check-check' : 'clock'} size={13} />
                        <span>{r.name}</span>
                    </div>
                {/each}
            </div>
        {/if}

        {#if chat.reactionChips(m).length}
            <div class="dcv-reactions">
                {#each chat.reactionChips(m) as chip (chip.emoji)}
                    <button class="dcv-react-chip" class:mine={chip.byMe} on:click={() => chat.toggleReaction(m, chip.emoji)} title={chip.byMe ? 'Reaksimu — klik untuk cabut' : 'Reaksi'}>
                        <span class="dcv-react-emoji">{chip.emoji}</span><span class="dcv-react-count">{chip.count}</span>
                    </button>
                {/each}
            </div>
        {/if}

        {#if view.reactBarFor === m.id}
            <div class="dcv-react-bar">
                {#each view.QUICK_REACTIONS as emoji}
                    <button class="dcv-react-pick" on:click={() => view.reactAndClose(m, emoji)} aria-label={'Reaksi ' + emoji}>{emoji}</button>
                {/each}
            </div>
        {/if}
    </div>

    <div class="dcv-row-hover">
        <button class="dcv-msg-act" title="Reaksi" aria-label="Reaksi" on:click={() => view.toggleReactBar(m.id)}>
            <Icon name="smile" size={13} />
        </button>
        {#if !m.file && !m.invite && !m.card}
            <button class="dcv-msg-act" title="Balas" aria-label="Balas" on:click={() => view.startReply(m)}>
                <Icon name="chevron-left" size={13} />
            </button>
        {/if}
        {#if mine && !m.file && !m.invite && !m.card}
            <button class="dcv-msg-act" title="Edit" aria-label="Edit" on:click={() => view.startEdit(m)}>
                <Icon name="pencil" size={13} />
            </button>
        {/if}
    </div>
</div>
