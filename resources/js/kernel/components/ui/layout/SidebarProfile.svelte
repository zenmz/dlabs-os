<!-- SidebarProfile: account header at the top of a <Sidebar> (avatar + title + subtitle); `interactive` renders a button and forwards click. Part of @dlabsos/ui. -->
<script>
    import Avatar from '../feedback/Avatar.svelte';

    export let title = '';
    export let subtitle = '';
    export let src = '';
    export let interactive = false;
</script>

<svelte:element
    this={interactive ? 'button' : 'div'}
    type={interactive ? 'button' : undefined}
    class="dlabsos-sidebar-profile"
    class:is-interactive={interactive}
    role={interactive ? undefined : 'group'}
    on:click
>
    <Avatar {src} name={title} size={36} />
    <span class="dlabsos-sidebar-profile-text">
        <span class="dlabsos-sidebar-profile-title">{title}</span>
        {#if subtitle}<span class="dlabsos-sidebar-profile-subtitle">{subtitle}</span>{/if}
    </span>
</svelte:element>

<style>
    @layer dlabsos.components {
    .dlabsos-sidebar-profile {
        display: flex;
        align-items: center;
        gap: var(--dlabsos-space-3);
        width: 100%;
        padding: var(--dlabsos-space-2) var(--dlabsos-space-2);
        margin-bottom: var(--dlabsos-space-2);
        border: none;
        border-radius: var(--dlabsos-radius-md);
        background: transparent;
        color: var(--dlabsos-text);
        text-align: left;
    }

    .dlabsos-sidebar-profile.is-interactive {
        cursor: pointer;
    }

    .dlabsos-sidebar-profile.is-interactive:hover {
        background: var(--dlabsos-fill-secondary);
    }

    .dlabsos-sidebar-profile-text {
        display: flex;
        flex-direction: column;
        min-width: 0;
    }

    .dlabsos-sidebar-profile-title {
        font-size: var(--dlabsos-fs-body);
        font-weight: var(--dlabsos-fw-semibold);
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
    }

    .dlabsos-sidebar-profile-subtitle {
        font-size: var(--dlabsos-fs-sm);
        color: var(--dlabsos-text-muted);
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
    }
    }
</style>
