<script>
    // Aksi yang disumbang paket lain ke header percakapan 1:1 (mis. "Kirim paket" dari
    // DNode). Sama seperti CardSlot: DChat menyediakan tempat, kernel yang memvalidasi
    // dan menggerbangi, paket penyumbang yang merender.
    import { onDestroy } from 'svelte';
    import { listThreadActions, mountThreadAction, unmountCard } from '@dlabsos/kernel/desktop/cardLoader.js';
    import { useDchat } from '../context.js';

    let { peerEndpointId } = $props();

    const { ctx, chat } = useDchat();
    const kinds = listThreadActions();

    const nodes = new Map();

    function pasang(node, kind) {
        nodes.set(kind, node);
        mountThreadAction(node, {
            kind,
            peerEndpointId,
            windowId: ctx?.windowId,
            sendCard: (peer, card) => chat.sendCard(peer, card),
        });

        return {
            destroy() {
                nodes.delete(kind);
                unmountCard(node);
            },
        };
    }

    onDestroy(() => {
        for (const node of nodes.values()) unmountCard(node);
        nodes.clear();
    });
</script>

{#each kinds as kind (kind)}
    <span use:pasang={kind}></span>
{/each}
