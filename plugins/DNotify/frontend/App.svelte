<script>
    import { Sidebar, NavItem, Split, Content, PageHeader } from '@dlabsos/ui';
    import Inbox from './components/Inbox.svelte';
    import Settings from './components/Settings.svelte';

    export let ctx;

    const t = ctx.t;
    const unread = ctx.notify.center.unread;
    let active = ctx.args?.view === 'settings' ? 'settings' : 'inbox';
</script>

<Split>
    <Sidebar key="dnotify">
        <NavItem icon="inbox" label={$unread ? `${$t('nav.inbox')} (${$unread})` : $t('nav.inbox')} active={active === 'inbox'} on:click={() => (active = 'inbox')} />
        <NavItem icon="sliders-horizontal" label={$t('nav.settings')} active={active === 'settings'} on:click={() => (active = 'settings')} />
    </Sidebar>
    <!-- The inbox owns its scroller so its sticky day headings sit under a fixed header. -->
    <Content flush={active === 'inbox'}>
        {#if active === 'inbox'}
            <Inbox {ctx} />
        {:else}
            <PageHeader title={$t('nav.settings')} nav={false} />
            <Settings {ctx} />
        {/if}
    </Content>
</Split>
