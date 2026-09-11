<script>
    import { Split, Sidebar, Content, Badge } from '@dlabsos/ui';
    import { createReleasePublishingStore } from './store/release-publishing.svelte.js';
    import { provideDmarketReleasePublishing } from './context.js';
    import UnlockReleaseSignerDialog from './components/UnlockReleaseSignerDialog.svelte';
    import ReleasePublishing from './components/ReleasePublishing.svelte';

    // RUNES: lihat catatan sama di dmarket-reseller-admin/App.svelte — sebagai komponen legacy,
    // pil status signer di StatusBar di-untrack compiler sehingga beku di keadaan awal.
    let { ctx } = $props();

    const admin = createReleasePublishingStore({ toast: (m) => ctx?.ui?.toast?.(m), apiBase: ctx.apiBase });
    provideDmarketReleasePublishing({ ctx, admin });

    function openUnlock() {
        ctx?.ui?.dialog({
            component: UnlockReleaseSignerDialog,
            props: { signer: admin.signer.release, admin },
        });
    }

    // Pil status tetap bisa diklik untuk membuka kunci lewat `onClick` di kontrak item.
    $effect(() => {
        const s = admin.signer.release;
        ctx.window.setStatus({
            left: [{
                text: `⚿ release ${s.unlocked ? 'unlocked' : 'locked'}${s.certId ? ` · ${s.certId}` : ''}`,
                tone: s.unlocked ? 'success' : 'muted',
                onClick: s.unlocked ? undefined : openUnlock,
            }],
        });
    });
</script>

<Split>
    <Sidebar key="dmarket-release-publishing">
        <div class="dmp-mode-row">
            <Badge variant="accent" text="Release Signer" />
        </div>
    </Sidebar>

    <Content>
        <ReleasePublishing />
    </Content>

</Split>

<style>
    @layer dlabsos.components {
        .dmp-mode-row { padding: 0 var(--dlabsos-space-2) var(--dlabsos-space-2); }
    }
</style>
