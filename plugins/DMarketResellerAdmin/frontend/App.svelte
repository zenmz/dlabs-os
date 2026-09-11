<script>
    import { Split, Sidebar, Content, Badge } from '@dlabsos/ui';
    import { createResellerAdminStore } from './store/reseller-admin.svelte.js';
    import { provideDmarketResellerAdmin } from './context.js';
    import UnlockAdminSignerDialog from './components/UnlockAdminSignerDialog.svelte';
    import ResellerManagement from './components/ResellerManagement.svelte';

    // RUNES: sebagai komponen legacy, ekspresi template yang menyentuh `admin` (store dari
    // const, bukan prop) di-untrack compiler → pil status signer beku "locked" walau signer
    // sudah dibuka. `$props()` mengembalikan pelacakan normal.
    let { ctx } = $props();

    const admin = createResellerAdminStore({ toast: (m) => ctx?.ui?.toast?.(m), apiBase: ctx.apiBase });
    provideDmarketResellerAdmin({ ctx, admin });

    function openUnlock() {
        ctx?.ui?.dialog({
            component: UnlockAdminSignerDialog,
            props: { signer: admin.signer.operational, admin },
        });
    }

    $effect(() => {
        const s = admin.signer.operational;
        ctx.window.setStatus({
            left: [{
                text: `⚿ operational ${s.unlocked ? 'unlocked' : 'locked'}${s.certId ? ` · ${s.certId}` : ''}`,
                tone: s.unlocked ? 'success' : 'muted',
                onClick: s.unlocked ? undefined : openUnlock,
            }],
        });
    });
</script>

<Split>
    <Sidebar key="dmarket-reseller-admin">
        <div class="dmr-mode-row">
            <Badge variant="accent" text="Operational Signer" />
        </div>
    </Sidebar>

    <Content>
        <ResellerManagement />
    </Content>

</Split>

<style>
    @layer dlabsos.components {
        .dmr-mode-row { padding: 0 var(--dlabsos-space-2) var(--dlabsos-space-2); }
    }
</style>
