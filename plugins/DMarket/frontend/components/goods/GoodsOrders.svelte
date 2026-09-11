<!--
  GoodsOrders — daftar pesanan barang fisik. Satu komponen untuk dua sisi
  (`side="buyer"` / `side="seller"`); yang membedakan cuma pesanan mana yang
  ditampilkan, karena aksinya sudah ditentukan `allowed` dari server.

  Tiga peringatan di bawah datang dari server dan WAJIB tetap tampil — di layar
  inilah orang mengambil keputusan yang tak bisa ditarik.
-->
<script>
    import { Toolbar, Button, EmptyState } from '@dlabsos/ui';
    import { useDmarket } from '../../context.js';
    import OrderRow from './OrderRow.svelte';
    import ContactDialog from './ContactDialog.svelte';
    import AcceptOrderDialog from './AcceptOrderDialog.svelte';
    import ShipDialog from './ShipDialog.svelte';
    import DisputeDialog from './DisputeDialog.svelte';
    import ReceiptDialog from './ReceiptDialog.svelte';
    import ReportPaymentGoodsDialog from './ReportPaymentGoodsDialog.svelte';
    import UnlockSignerDialog from '@dlabsos/kernel/components/dmarket/UnlockSignerDialog.svelte';

    export let side = 'buyer';

    const { ctx, goods } = useDmarket();

    // Getter store runes DIBACA DI TEMPLATE, bukan lewat `$: list = goods.…`:
    // komponen legacy-mode tak melacak getter runes, jadi daftar akan membeku di
    // isi pertama. Jebakan ini sudah pernah menggigit di repo ini.
    const listFor = (which) => (which === 'buyer' ? goods.buyerOrders : goods.sellerOrders);

    const open = (title, component, props) => ctx.ui.dialog({ title, component, props: { ...props, store: goods } });

    function received(order) {
        const signer = { unlocked: false, unlocking: false };
        ctx.ui.dialog({
            title: 'Konfirmasi Barang Diterima',
            component: UnlockSignerDialog,
            props: {
                signer,
                description: 'Key buyer dipakai menandatangani konfirmasi penerimaan. Barang tak sesuai? Sengketa tetap bisa dibuka setelah ini.',
                onUnlock: async (passphrase) => {
                    signer.unlocking = true;
                    await goods.confirmReceived(order.order_id, { passphrase });
                    signer.unlocking = false;
                },
            },
        });
    }
</script>

<div class="dm-go">
    <h2 class="dm-go-title">{side === 'buyer' ? 'Pesanan Saya' : 'Pesanan Masuk'}</h2>

    <Toolbar>
        <span class="dm-go-count">{listFor(side).length} pesanan</span>
        <svelte:fragment slot="end">
            <Button variant="ghost" size="sm" icon="rotate-cw" iconOnly title="Muat ulang" on:click={() => goods.loadOrders()} />
        </svelte:fragment>
    </Toolbar>

    <div class="dm-go-notice">
        <p>{goods.orderNotices?.payment_risk ?? ''}</p>
        <p>{goods.orderNotices?.dispute ?? ''}</p>
    </div>

    {#if listFor(side).length === 0}
        <EmptyState
            icon="mailbox"
            title={side === 'buyer' ? 'Belum ada pesanan' : 'Belum ada pesanan masuk'}
            description={side === 'buyer'
                ? 'Pesanan yang kamu buat dari daftar barang muncul di sini.'
                : 'Pesanan dari pembeli yang mengikuti lapakmu muncul di sini.'}
        />
    {:else}
        <div class="dm-go-list">
            {#each listFor(side) as order (order.order_id + order.role)}
                <OrderRow
                    {order}
                    store={goods}
                    on:contact={(e) => open('Kirim Alamat', ContactDialog, { order: e.detail, notice: goods.orderNotices?.pii })}
                    on:pay={(e) => open('Lapor Pembayaran', ReportPaymentGoodsDialog, { order: e.detail })}
                    on:accept={(e) => open('Terima Pesanan', AcceptOrderDialog, { order: e.detail })}
                    on:ship={(e) => open('Kirim Barang', ShipDialog, { order: e.detail })}
                    on:received={(e) => received(e.detail)}
                    on:receipt={(e) => open('Beri Kesaksian', ReceiptDialog, { order: e.detail })}
                    on:dispute={(e) => open('Buka Sengketa', DisputeDialog, { order: e.detail, notice: goods.orderNotices?.dispute })}
                    on:respond={(e) => open('Tanggapi Sengketa', DisputeDialog, { order: e.detail, respond: true, notice: goods.orderNotices?.dispute })}
                />
            {/each}
        </div>
    {/if}
</div>

<style>
    @layer dlabsos.components {
        .dm-go { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); height: 100%; }
        .dm-go-title { margin: 0; font-size: var(--dlabsos-fs-lg); }
        .dm-go-count { font-size: var(--dlabsos-fs-sm); color: var(--dlabsos-text-muted); }
        .dm-go-notice { display: flex; flex-direction: column; gap: var(--dlabsos-space-1); padding: var(--dlabsos-space-2); border: 1px solid var(--dlabsos-divider); border-radius: var(--dlabsos-radius-md); }
        .dm-go-notice p { margin: 0; font-size: var(--dlabsos-fs-sm); color: var(--dlabsos-text-muted); }
        .dm-go-list { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); overflow: auto; }
    }
</style>
