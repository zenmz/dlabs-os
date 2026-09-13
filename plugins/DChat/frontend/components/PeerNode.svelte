<script>
    // Node custom xyflow untuk Peer Map. Status cuma connected/disconnected (koneksi P2P nyata
    // via chat.onlinePeers) — BUKAN online/offline presence CF KV.
    import { Handle, Position } from '@xyflow/svelte';
    import { StatusDot } from '@dlabsos/ui';
    import PeerSigil from './PeerSigil.svelte';

    let { data } = $props();
</script>

<div class="dcv-peer-node" class:is-self={data.self} class:is-connected={data.connected}>
    <Handle type="target" position={Position.Top} />
    <PeerSigil id={data.id ?? data.name} variant={data.self ? 'self' : 'peer'} size={data.self ? 40 : 32} />
    <div class="dcv-peer-node-name">{data.name}</div>
    {#if !data.self}
        <StatusDot state={data.connected ? 'success' : 'neutral'} size="sm" />
    {/if}
    <Handle type="source" position={Position.Bottom} />
</div>

<style>
    @layer dlabsos.components {
        .dcv-peer-node {
            display: flex; flex-direction: column; align-items: center; gap: 0.25rem;
            padding: 0.5rem 0.6rem; border-radius: var(--dlabsos-radius-md);
            background: var(--dlabsos-panel-bg); border: 1px solid var(--dlabsos-surface-border);
            box-shadow: var(--dlabsos-shadow-sm); min-width: 5.5rem;
        }
        .dcv-peer-node.is-self { border-color: rgb(var(--dlabsos-blue-rgb) / 0.5); background: rgb(var(--dlabsos-blue-rgb) / 0.08); }
        .dcv-peer-node.is-connected { border-color: rgb(var(--dlabsos-blue-rgb) / 0.35); }
        .dcv-peer-node:not(.is-connected):not(.is-self) { opacity: 0.55; }
        .dcv-peer-node-name {
            font-size: 0.7rem; font-weight: 600; color: var(--dlabsos-text); text-align: center;
            max-width: 7rem; overflow: hidden; text-overflow: ellipsis; white-space: nowrap;
        }
    }
</style>
