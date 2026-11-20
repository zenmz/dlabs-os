<script>
    import Package from '@lucide/svelte/icons/package';

    import { createApi } from '../lib/packageApi.js';
    import { PACKAGE_OFFER } from '../lib/card.js';
    import { useDchat } from '../context.js';
    import PackagePickerDialog from './PackagePickerDialog.svelte';

    export let peerEndpointId;

    const { ctx, chat } = useDchat();
    const api = createApi(ctx.apiBase);
    const t = ctx.t;

    async function open() {
        const pilihan = await ctx.ui.dialog({
            title: $t('send.title'),
            component: PackagePickerDialog,
            props: { ctx },
        });

        if (!pilihan) return;

        try {
            const { job_id: jobId } = await api.offer({
                endpoint_id: peerEndpointId,
                type: pilihan.type,
                slug: pilihan.slug,
            });

            // The card travels the normal message path: only a pointer crosses, details are read from each machine's API.
            await chat.sendCard(peerEndpointId, { kind: PACKAGE_OFFER, ref: jobId });
            ctx.ui.toast($t('send.offered', { name: pilihan.name }));
        } catch (e) {
            ctx.ui.toast(e.message);
        }
    }
</script>

<button class="dcp-send" type="button" title={$t('send.title')} on:click={open}>
    <Package size={15} />
</button>

<style>
    .dcp-send {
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
    .dcp-send:hover {
        background: var(--dlabsos-surface-2, rgba(127, 127, 127, 0.12));
        color: var(--dlabsos-text);
    }
</style>
