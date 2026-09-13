<script>
    import Package from '@lucide/svelte/icons/package';

    import { createApi } from './api.js';
    import PackagePicker from './PackagePicker.svelte';

    export let ctx;
    export let peerEndpointId;

    const api = createApi(ctx.apiBase);
    const t = ctx.t;

    async function open() {
        const pilihan = await ctx.ui.dialog({
            title: $t('send.title'),
            component: PackagePicker,
            props: { ctx },
        });

        if (!pilihan) return;

        try {
            const { job_id: jobId } = await api.offer({
                endpoint_id: peerEndpointId,
                type: pilihan.type,
                slug: pilihan.slug,
            });

            // Kartu dikirim sebagai pesan biasa lewat DChat — paket ini tak tahu-menahu
            // soal topic/CRDT; kernel yang merakit teksnya, DChat yang mengirimkannya.
            await ctx.cards?.send?.(peerEndpointId, { kind: 'dnode.package-offer', ref: jobId });
            ctx.ui.toast($t('send.offered', { name: pilihan.name }));
        } catch (e) {
            ctx.ui.toast(e.message);
        }
    }
</script>

<button class="dn-send" type="button" title={$t('send.title')} on:click={open}>
    <Package size={15} />
</button>

<style>
    .dn-send {
        display: inline-flex;
        align-items: center;
        justify-content: center;
        width: 28px;
        height: 28px;
        border: 0;
        border-radius: var(--dlabsos-radius-sm, 6px);
        background: none;
        color: var(--dlabsos-text-muted);
        cursor: pointer;
    }
    .dn-send:hover {
        background: var(--dlabsos-surface-2, rgba(127, 127, 127, 0.12));
        color: var(--dlabsos-text);
    }
</style>
