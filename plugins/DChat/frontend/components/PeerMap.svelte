<script>
    // Peer Map — visualisasi node-edge peer P2P. Scope MVP: star topology dari sudut pandang
    // node lokal ("aku" di tengah + kontak di sekeliling). Data 100% reuse dari chat.contacts/
    // chat.onlinePeers (sudah reaktif, live-update via presence event) — tak ada subscribe P2P baru.
    import { SvelteFlow, Background, Controls } from '@xyflow/svelte';
    import '@xyflow/svelte/dist/style.css';
    import PeerNode from './PeerNode.svelte';
    import { computeLayout } from '../lib/peerLayout.js';
    import { useDchat } from '../context.js';

    const { chat } = useDchat();
    const nodeTypes = { peer: PeerNode };

    let flowNodes = $state([]);
    let flowEdges = $state([]);

    $effect(() => {
        const myId = chat.myId;
        const contacts = chat.contacts;
        const onlinePeers = chat.onlinePeers;
        if (!myId) return;

        const ids = ['self', ...contacts.map((c) => c.endpoint_id)];
        const edgeRefs = contacts
            .filter((c) => onlinePeers.has(c.endpoint_id))
            .map((c) => ({ source: 'self', target: c.endpoint_id }));

        const positions = computeLayout(
            ids.map((id) => ({ id })),
            edgeRefs.map((e) => ({ ...e })),
        );

        flowNodes = [
            {
                id: 'self',
                type: 'peer',
                position: positions.get('self') ?? { x: 400, y: 300 },
                data: { id: chat.myId ?? 'self', name: chat.nickname || 'Aku', self: true, connected: true },
            },
            ...contacts.map((c) => ({
                id: c.endpoint_id,
                type: 'peer',
                position: positions.get(c.endpoint_id) ?? { x: 0, y: 0 },
                data: {
                    id: c.endpoint_id,
                    name: c.name || c.endpoint_id.slice(0, 8),
                    self: false,
                    connected: onlinePeers.has(c.endpoint_id),
                },
            })),
        ];

        flowEdges = edgeRefs.map((e) => ({
            id: `${e.source}-${e.target}`,
            source: e.source,
            target: e.target,
        }));
    });
</script>

<div class="dcv-peer-map">
    <SvelteFlow bind:nodes={flowNodes} bind:edges={flowEdges} {nodeTypes} fitView>
        <Background />
        <Controls />
    </SvelteFlow>
</div>

<style>
    @layer dlabsos.components {
        .dcv-peer-map { display: flex; flex: 1; min-height: 0; min-width: 0; }
    }
</style>
