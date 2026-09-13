<!--
  Layar pengganti (bukan modal) yang di-mount ke body window/surface widget
  alih-alih plugin/widget-nya sendiri, saat manifest.license.required=true tapi
  entitlement tak aktif (absent/expired/revoked/quarantined). Dipasang langsung
  via mount()/unmount() dari 'svelte' (bukan lewat mountSurface plugin/widget) —
  lihat Window.svelte & WidgetHost.svelte. Bagian dari loader gating Fase 5
  lanjutan, docs/00-reference/60-licensing/README.md.
-->
<script>
    import Lock from '@lucide/svelte/icons/lock';
    import { EmptyState, Button } from '@dlabsos/ui';
    import { t } from '@dlabsos/i18n';

    /** @type {string} */
    export let productId;
    /** @type {{status: string, reason_code: string|null}} */
    export let decision;
    /** @type {(productId: string) => void} */
    export let openMarket;

    $: MESSAGES = {
        absent: $t('licenseGate.status.absent'),
        expired: $t('licenseGate.status.expired'),
        revoked: $t('licenseGate.status.revoked'),
        quarantined: $t('licenseGate.status.quarantined'),
    };

    $: description = MESSAGES[decision?.status] ?? $t('licenseGate.status.default');
</script>

<div class="license-gate">
    <EmptyState icon={Lock} title={$t('licenseGate.title')} {description}>
        <svelte:fragment slot="action">
            <Button variant="primary" size="sm" on:click={() => openMarket(productId)}>{$t('licenseGate.openMarket')}</Button>
        </svelte:fragment>
    </EmptyState>
</div>

<style>
    .license-gate {
        display: flex;
        align-items: center;
        justify-content: center;
        width: 100%;
        height: 100%;
        min-height: 8rem;
    }
</style>
