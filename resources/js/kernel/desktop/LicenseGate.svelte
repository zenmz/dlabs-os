<!--
  Layar pengganti (bukan modal) yang di-mount ke body window/surface widget
  alih-alih plugin/widget-nya sendiri, saat manifest.license.required=true tapi
  entitlement tak aktif (absent/expired/revoked/quarantined). Dipasang langsung
  via mount()/unmount() dari 'svelte' (bukan lewat mountSurface plugin/widget) —
  lihat Window.svelte & WidgetHost.svelte. Bagian dari loader gating Fase 5
  lanjutan, docs/00-reference/60-licensing.md.
-->
<script>
    import Lock from '@lucide/svelte/icons/lock';
    import { EmptyState, Button } from '@dlabsos/ui';

    /** @type {string} */
    export let productId;
    /** @type {{status: string, reason_code: string|null}} */
    export let decision;
    /** @type {(productId: string) => void} */
    export let openMarket;

    const MESSAGES = {
        absent: 'Belum ada lisensi untuk fitur ini.',
        expired: 'Lisensi sudah kedaluwarsa.',
        revoked: 'Lisensi dicabut.',
        quarantined: 'Lisensi sedang diverifikasi ulang — coba lagi sebentar.',
    };

    $: description = MESSAGES[decision?.status] ?? 'Fitur ini butuh lisensi aktif.';
</script>

<div class="license-gate">
    <EmptyState icon={Lock} title="Fitur premium" {description}>
        <svelte:fragment slot="action">
            <Button variant="primary" size="sm" on:click={() => openMarket(productId)}>Buka DMarket</Button>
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
