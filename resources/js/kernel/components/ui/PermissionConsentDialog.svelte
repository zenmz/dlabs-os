<!--
  PermissionConsentDialog: Kernel consent dialog shown prior to installing or upgrading
  packages that request system permissions or elevated capabilities (P3.8).
  Rendered through ctx.ui.dialog({ chrome: true }).
-->
<script>
    import { Button, Alert, Badge } from '@dlabsos/ui';
    import { t } from '@dlabsos/i18n';

    export let manifest = {};
    export let permissions = {};
    export let diff = null;
    export let close;

    $: packageName = manifest?.name || manifest?.slug || 'Package';
    $: packageVersion = manifest?.version || '0.1.0';
    $: isUpgrade = !!diff?.has_new_permissions;

    $: permissionItems = diff?.all_permissions || diff?.new_permissions || [];
    $: newTitles = new Set((diff?.new_permissions || []).map((p) => p.title));

    function isNewItem(item) {
        return newTitles.has(item.title);
    }

    function badgeVariant(danger) {
        if (danger === 'high') return 'danger';
        if (danger === 'medium') return 'warn';
        return 'default';
    }
</script>

<div class="dl-consent">
    <div class="dl-consent-header">
        <h3 class="dl-consent-pkg">{packageName} <span class="dl-consent-version">v{packageVersion}</span></h3>
        <p class="dl-consent-desc">
            {$t('permissions.dialogSubtitle', { name: packageName })}
        </p>
    </div>

    {#if isUpgrade}
        <Alert variant="warn" title={$t('permissions.warningTitle')}>
            {$t('permissions.warningNewPerms')}
        </Alert>
    {:else}
        <Alert variant="info" title={$t('permissions.warningTitle')}>
            {$t('permissions.warningNotice')}
        </Alert>
    {/if}

    <div class="dl-consent-items">
        {#if permissionItems.length > 0}
            {#each permissionItems as item}
                <div class="dl-perm-row" class:dl-perm-new={isNewItem(item)}>
                    <div class="dl-perm-header">
                        <span class="dl-perm-title">{item.title}</span>
                        <div class="dl-perm-badges">
                            {#if isNewItem(item)}
                                <Badge variant="danger">{$t('permissions.badgeNew')}</Badge>
                            {/if}
                            <Badge variant={badgeVariant(item.danger)}>{item.danger}</Badge>
                        </div>
                    </div>
                    {#if item.detail}
                        <p class="dl-perm-detail">{item.detail}</p>
                    {/if}
                </div>
            {/each}
        {:else}
            <div class="dl-perm-empty">
                {$t('permissions.standardSandboxOnly')}
            </div>
        {/if}
    </div>

    <div class="dl-consent-actions">
        <Button type="button" variant="default" on:click={() => close(false)}>
            {$t('permissions.actionCancel')}
        </Button>
        <Button type="submit" variant={isUpgrade || permissionItems.some(i => i.danger === 'high') ? 'danger' : 'primary'} on:click={() => close(true)}>
            {$t('permissions.actionGrant')}
        </Button>
    </div>
</div>

<style>
    .dl-consent {
        display: flex;
        flex-direction: column;
        gap: 0.85rem;
    }

    .dl-consent-header {
        display: flex;
        flex-direction: column;
        gap: 0.25rem;
    }

    .dl-consent-pkg {
        margin: 0;
        font-size: var(--dlabsos-fs-lg, 1.15rem);
        font-weight: 600;
        color: var(--dlabsos-text, #1e293b);
    }

    .dl-consent-version {
        font-size: var(--dlabsos-fs-sm, 0.85rem);
        font-weight: normal;
        color: var(--dlabsos-muted, #64748b);
        margin-left: 0.25rem;
    }

    .dl-consent-desc {
        margin: 0;
        font-size: var(--dlabsos-fs-sm, 0.875rem);
        color: var(--dlabsos-muted, #64748b);
    }

    .dl-consent-items {
        display: flex;
        flex-direction: column;
        gap: 0.5rem;
        max-height: 260px;
        overflow-y: auto;
        padding-right: 0.25rem;
    }

    .dl-perm-row {
        display: flex;
        flex-direction: column;
        gap: 0.2rem;
        padding: 0.6rem 0.75rem;
        background: var(--dlabsos-card-bg, #f8fafc);
        border: 1px solid var(--dlabsos-border, #e2e8f0);
        border-radius: var(--dlabsos-radius-md, 6px);
    }

    .dl-perm-row.dl-perm-new {
        border-color: var(--dlabsos-danger, #ef4444);
        background: var(--dlabsos-danger-bg-subtle, #fef2f2);
    }

    .dl-perm-header {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 0.5rem;
    }

    .dl-perm-title {
        font-size: var(--dlabsos-fs-sm, 0.875rem);
        font-weight: 600;
        color: var(--dlabsos-text, #1e293b);
    }

    .dl-perm-badges {
        display: flex;
        align-items: center;
        gap: 0.35rem;
    }

    .dl-perm-detail {
        margin: 0;
        font-size: var(--dlabsos-fs-xs, 0.75rem);
        color: var(--dlabsos-muted, #64748b);
    }

    .dl-perm-empty {
        padding: 1rem;
        text-align: center;
        color: var(--dlabsos-muted, #64748b);
        font-size: var(--dlabsos-fs-sm, 0.875rem);
    }

    .dl-consent-actions {
        display: flex;
        justify-content: flex-end;
        gap: 0.5rem;
        margin-top: 0.5rem;
        padding-top: 0.5rem;
        border-top: 1px solid var(--dlabsos-border, #e2e8f0);
    }
</style>
