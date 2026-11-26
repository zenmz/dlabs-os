<script>
    // Body of the pre-install dialog; the host renders the Cancel/Install actions.
    import { SettingsList, Row, Badge } from '@dlabsos/ui';

    export let t;
    export let pkg;
</script>

<div class="dsys-review">
    <p class="dsys-review-lead">
        {pkg.installed && pkg.installed_version
            ? $t('review.upgrade', { name: pkg.name, from: pkg.installed_version, to: pkg.version ?? '?' })
            : $t('review.fresh', { name: pkg.name, version: pkg.version ?? '?' })}
    </p>

    {#if pkg.sdk === null}
        <p class="dsys-review-legacy">{$t('review.legacy')}</p>
    {:else if pkg.permissions.length === 0}
        <p>{$t('review.none')}</p>
    {:else}
        <p>{$t('review.asks')}</p>
        <SettingsList>
            {#each pkg.permissions as permission (permission.name)}
                <Row title={permission.label} description={permission.name}>
                    {#if permission.new}<Badge>{$t('review.newBadge')}</Badge>{/if}
                </Row>
            {/each}
        </SettingsList>
    {/if}
</div>

<style>
    .dsys-review { display: flex; flex-direction: column; gap: var(--dlabsos-space-3, 0.75rem); }
    .dsys-review p { margin: 0; }
    .dsys-review-legacy { color: var(--dlabsos-warning, inherit); }
</style>
