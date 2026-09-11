<script>
    import { onMount } from 'svelte';
    import { Split, Sidebar, Content, Badge, Toolbar, StatusDot, Input } from '@dlabsos/ui';
    import { createOrderApprovalStore } from './store/order-approval.svelte.js';
    import { provideDmarketOrderApproval } from './context.js';
    import UnlockSignerDialog from '@dlabsos/kernel/components/dmarket/UnlockSignerDialog.svelte';
    import OrderApprovals from './components/OrderApprovals.svelte';

    // RUNES: alasan sama dengan dmarket-reseller-admin — sebagai komponen legacy,
    // ekspresi yang menyentuh `admin` (store dari const, bukan prop) di-untrack
    // compiler sehingga status signer beku di keadaan awal.
    let { ctx } = $props();

    const admin = createOrderApprovalStore({ toast: (m) => ctx?.ui?.toast?.(m), apiBase: ctx.apiBase });
    provideDmarketOrderApproval({ ctx, admin });

    onMount(() => {
        admin.loadOrders();
    });

    // Footer window (chrome kernel) — hanya status signer; kontrolnya ada di Toolbar.
    $effect(() => {
        const unlocked = admin.signer.operational.unlocked;
        ctx.window.setStatus({
            left: [{
                text: `⚿ operational ${unlocked ? 'unlocked' : 'locked'}`,
                tone: unlocked ? 'success' : 'muted',
            }],
        });
    });

    function openUnlock() {
        ctx?.ui?.dialog({
            component: UnlockSignerDialog,
            props: {
                signer: admin.signer.operational,
                kind: 'operational',
                onUnlock: (passphrase) => admin.unlockSigner('operational', passphrase),
            },
        });
    }
</script>

<Split>
    <Sidebar key="dmarket-order-approval">
        <div class="dmo-mode-row">
            <Badge variant="accent" text="Operational Signer" />
        </div>
    </Sidebar>

    <Content>
        <!-- Field cert_id & tombol buka kunci PINDAH ke sini dari status bar: footer
             window adalah tempat status, bukan tempat kontrol yang diisi/diklik. -->
        <Toolbar>
            <span class="dmo-cert-field">
                cert_id
                <Input size="sm" bind:value={admin.signer.operational.certId} placeholder="#OSC-07" />
            </span>
            <span slot="end">
                <button
                    type="button"
                    class="dmo-signer-pill"
                    class:is-unlocked={admin.signer.operational.unlocked}
                    disabled={admin.signer.operational.unlocked}
                    on:click={openUnlock}
                >
                    <StatusDot state={admin.signer.operational.unlocked ? 'success' : 'neutral'} size="sm" />
                    ⚿ operational {admin.signer.operational.unlocked ? 'unlocked' : 'locked'}
                </button>
            </span>
        </Toolbar>

        <OrderApprovals />
    </Content>
</Split>

<style>
    @layer dlabsos.components {
        .dmo-mode-row { padding: 0 var(--dlabsos-space-2) var(--dlabsos-space-2); }
        .dmo-cert-field { display: inline-flex; align-items: center; gap: var(--dlabsos-space-1); font-size: var(--dlabsos-fs-xs); color: var(--dlabsos-text-muted); margin-right: var(--dlabsos-space-3); }
        .dmo-signer-pill { display: inline-flex; align-items: center; gap: var(--dlabsos-space-1); border: none; background: transparent; color: var(--dlabsos-text-muted); font-size: var(--dlabsos-fs-xs); cursor: pointer; padding: 0.1rem 0.5rem; }
        .dmo-signer-pill:not(:disabled):hover { color: var(--dlabsos-text); }
        .dmo-signer-pill:disabled { cursor: default; color: var(--dlabsos-text); }
        .dmo-signer-pill.is-unlocked { color: var(--dlabsos-green); }
    }
</style>
