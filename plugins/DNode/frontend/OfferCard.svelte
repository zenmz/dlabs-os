<script>
    import { onMount, onDestroy } from 'svelte';
    import { Badge, Button, Spinner } from '@dlabsos/ui';
    import Package from '@lucide/svelte/icons/package';

    import { createApi } from './api.js';
    import { formatBytes, stateVariant } from './lib/format.js';

    export let ctx;
    export let jobId;

    const api = createApi(ctx.apiBase);
    const t = ctx.t;

    let job = null;
    let error = '';
    let busy = false;
    let timer;

    // Kartu dan tawaran datang lewat dua frame mailbox terpisah — urutannya tak dijamin.
    // Kartu yang mendahului tawarannya menampilkan "menunggu rincian", bukan galat.
    async function refresh() {
        try {
            job = (await api.job(jobId)).job;
            error = '';
        } catch (e) {
            job = null;
            error = e.message;
        }
    }

    function bergerak(state) {
        return ['offered', 'accepted', 'sent', 'installing'].includes(state);
    }

    onMount(() => {
        refresh();
        timer = setInterval(() => {
            if (!job || bergerak(job.state)) refresh();
        }, 3000);
    });

    onDestroy(() => clearInterval(timer));

    // Hanya bermakna di sisi PENERIMA: `installed_version` dibaca dari mesin yang
    // menampilkan kartu, jadi di sisi pengirim ia selalu terisi dan tak menyatakan apa pun.
    // Hanya bermakna di sisi PENERIMA dan hanya SELAGI menunggu keputusan:
    // `installed_version` dibaca dari mesin yang menampilkan kartu, jadi di sisi pengirim
    // ia selalu terisi, dan sesudah terpasang ia menyebut paket yang baru saja mendarat.
    $: menimpa = job?.direction === 'inbound'
        && job?.state === 'offered'
        && job?.installed_version != null;

    async function decide(accept) {
        if (busy) return;

        if (accept) {
            const pesan = menimpa
                ? $t('offer.replaceConfirm', {
                    name: job.name ?? job.slug,
                    installed: job.installed_version,
                    incoming: job.version ?? '?',
                })
                : $t('offer.installConfirm', { name: job.name ?? job.slug, version: job.version ?? '?' });

            // Menimpa menuntut slug-nya diketik: satu klik terlalu tipis untuk operasi
            // yang mengganti paket yang mesin ini sudah percayai.
            const ok = await ctx.ui.confirm({
                message: pesan,
                confirmWord: menimpa ? job.slug : null,
                confirmLabel: menimpa ? $t('offer.replace') : $t('offer.install'),
            });

            if (!ok) return;
        }

        busy = true;
        try {
            job = (accept ? await api.accept(jobId) : await api.decline(jobId)).job;
            error = '';
        } catch (e) {
            error = e.message;
        } finally {
            busy = false;
        }
    }

    async function selaluTerima() {
        const ok = await ctx.ui.confirm({
            message: $t('offer.autoConfirm'),
            confirmWord: 'otomatis',
            confirmLabel: $t('offer.autoEnable'),
        });
        if (!ok) return;

        try {
            await api.allowAutoSender({ endpoint_id: job.peer_endpoint_id });
            ctx.ui.toast($t('offer.autoEnabled'));
        } catch (e) {
            error = e.message;
        }
    }
</script>

<div class="dn-card">
    <div class="dn-head">
        <Package size={14} />
        <span class="dn-kind">{$t('offer.kind')}</span>
        {#if job}
            <Badge variant={stateVariant(job.state)}>{$t(`state.${job.state}`)}</Badge>
        {/if}
    </div>

    {#if !job && !error}
        <div class="dn-wait"><Spinner size={14} /> {$t('offer.waitingDetails')}</div>
    {:else if error}
        <div class="dn-error">{error}</div>
    {:else}
        <div class="dn-name">{job.name ?? job.slug}</div>
        <div class="dn-meta">
            {job.type} · {job.version ?? '—'} · {formatBytes(job.size)}
        </div>

        {#if menimpa}
            <!-- Menimpa paket terpasang adalah operasi yang berbeda dari memasang baru;
                 tanpa angkanya, keduanya terlihat sama persis. -->
            <div class="dn-replace">
                {$t('offer.replaces', { installed: job.installed_version, incoming: job.version ?? '?' })}
            </div>
        {/if}

        {#if job.reason}
            <div class="dn-reason">{job.reason}</div>
        {/if}

        {#if job.direction === 'inbound' && job.state === 'offered'}
            <div class="dn-warn">{$t('offer.runsAsServer')}</div>
            <div class="dn-actions">
                <Button size="sm" disabled={busy} on:click={() => decide(true)}>
                    {menimpa ? $t('offer.replace') : $t('offer.install')}
                </Button>
                <Button size="sm" variant="ghost" disabled={busy} on:click={() => decide(false)}>
                    {$t('offer.decline')}
                </Button>
                <button class="dn-auto" type="button" on:click={selaluTerima}>{$t('offer.auto')}</button>
            </div>
        {/if}
    {/if}
</div>

<style>
    .dn-card {
        display: flex;
        flex-direction: column;
        gap: 4px;
        padding: 10px 12px;
        border: 1px solid var(--dlabsos-border);
        border-radius: var(--dlabsos-radius-md, 10px);
        background: var(--dlabsos-surface-2, transparent);
        min-width: 240px;
    }
    .dn-head {
        display: flex;
        align-items: center;
        gap: 6px;
        color: var(--dlabsos-text-muted);
        font-size: 11px;
    }
    .dn-kind { text-transform: uppercase; letter-spacing: 0.04em; }
    .dn-name { font-weight: 600; }
    .dn-meta, .dn-replace, .dn-reason, .dn-warn, .dn-wait {
        font-size: 12px;
        color: var(--dlabsos-text-muted);
    }
    .dn-wait { display: flex; align-items: center; gap: 6px; }
    .dn-replace { color: var(--dlabsos-warning, #b45309); }
    .dn-error, .dn-warn { color: var(--dlabsos-danger, #b91c1c); }
    .dn-actions { display: flex; align-items: center; gap: 6px; margin-top: 6px; }
    .dn-auto {
        background: none;
        border: 0;
        padding: 0;
        font-size: 11px;
        color: var(--dlabsos-text-muted);
        text-decoration: underline;
        cursor: pointer;
    }
</style>
