<!--
  DMarketGovernance — shell. Sidebar 3 menu: "Root Council" (bootstrap+ajukan
  operasi, CouncilOps.svelte), "Proposal" (daftar+ceremony detail root,
  ProposalList.svelte), dan "Antrean Ops" (tinjau+terbitkan signing-request
  operational-signer dari DMarketOps, OpsQueue.svelte — cross-plugin fetch,
  lihat lib/opsApi.js). Root Council TETAP yang menandatangani cert ops,
  bukan plugin DMarketOps sendiri (ops cuma ajukan+menunggu).
-->
<script>
    import Key from '@lucide/svelte/icons/key';
    import ListChecks from '@lucide/svelte/icons/list-checks';
    import Inbox from '@lucide/svelte/icons/inbox';
    import { Split, Sidebar, Content, NavItem } from '@dlabsos/ui';
    import { createGovernanceStore } from './store/governance.svelte.js';
    import { provideDmarketGovernance } from './context.js';
    import CouncilOps from './components/CouncilOps.svelte';
    import ProposalList from './components/ProposalList.svelte';
    import OpsQueue from './components/OpsQueue.svelte';

    export let ctx;

    const admin = createGovernanceStore({ toast: (m) => ctx?.ui?.toast?.(m), apiBase: ctx.apiBase });
    provideDmarketGovernance({ ctx, admin });

    const SECTIONS = [
        { key: 'council', label: 'Root Council', icon: Key },
        { key: 'proposal', label: 'Proposal', icon: ListChecks },
        { key: 'ops', label: 'Antrean Ops', icon: Inbox },
    ];

    // Deep-link dari DMarket Ops (ctx.openWindow({ pluginSlug: 'dmarket-governance',
    // args: { focusRequestId } })) — langsung buka tab Antrean Ops & fokus request-nya.
    let active = ctx.args?.focusRequestId ? 'ops' : 'council';
</script>

<Split>
    <Sidebar key="dmarket-governance">
        {#each SECTIONS as s (s.key)}
            <NavItem icon={s.icon} label={s.label} active={active === s.key} on:click={() => (active = s.key)} />
        {/each}
    </Sidebar>

    <Content>
        {#if active === 'council'}
            <CouncilOps />
        {:else if active === 'proposal'}
            <ProposalList />
        {:else}
            <OpsQueue focusRequestId={ctx.args?.focusRequestId} />
        {/if}
    </Content>
</Split>
