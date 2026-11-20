<script>
    import PeerSigil from './PeerSigil.svelte';

    export let group;
    export let topic;
    export let size = 40;
</script>

{#if group?.avatar}
    <img class="dcv-group-avatar" src={group.avatar} alt="" width={size} height={size} style="width:{size}px;height:{size}px" />
{:else}
    <PeerSigil id={topic} variant="group" {size} />
{/if}
