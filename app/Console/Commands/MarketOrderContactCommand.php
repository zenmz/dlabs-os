<?php

namespace App\Console\Commands;

use App\Marketplace\Order\MarketplaceOrderService;
use App\Marketplace\Order\ShippingContact;
use Illuminate\Console\Command;
use Throwable;

/**
 * `market:order:contact` — pembeli mengirim alamat & kontak penerima.
 *
 * **Langkah tersendiri, dan itu disengaja.** Kalau alamat dikirim otomatis begitu
 * penjual menerima pesanan, pengungkapan data pribadi jadi dipicu aksi PENJUAL, dan
 * pembeli tak sempat mundur setelah melihat harga+ongkir finalnya.
 *
 * Data ini berjalan lewat mailbox terenkripsi 1:1 dan **tidak pernah** masuk
 * feed/broadcast atau objek bertanda tangan mana pun — yang menempel di bukti
 * pengiriman hanya hash-nya.
 */
class MarketOrderContactCommand extends Command
{
    protected $signature = 'market:order:contact
        {order-id}
        {name : nama penerima}
        {phone : nomor telepon penerima}
        {--line=* : baris alamat, boleh berulang}
        {--postal= : kode pos}
        {--notes= : catatan untuk kurir}';

    protected $description = 'Pembeli: kirim alamat & kontak penerima (terenkripsi, hanya setelah pesanan diterima)';

    public function handle(MarketplaceOrderService $orders): int
    {
        $lines = array_values((array) $this->option('line'));
        if ($lines === []) {
            $this->error('Minimal satu --line alamat wajib diisi.');

            return self::FAILURE;
        }

        $contact = new ShippingContact(
            recipientName: (string) $this->argument('name'),
            phone: (string) $this->argument('phone'),
            addressLines: $lines,
            postalCode: $this->option('postal'),
            notes: $this->option('notes'),
        );

        try {
            $orders->sendContact($this->argument('order-id'), $contact, time());
        } catch (Throwable $e) {
            $this->error('Gagal mengirim kontak: '.$e->getMessage());

            return self::FAILURE;
        }

        $this->info('Alamat terkirim ke penjual (terenkripsi, 1:1).');
        $this->line('Komitmen alamat: '.substr($contact->contactHash(), 0, 16).'… — inilah yang menempel di bukti pengiriman, bukan alamatnya.');
        $this->warn('Alamatmu kini ada di komputer penjual. Sistem tak bisa menariknya kembali; retensi lokalmu sendiri diatur market:order:purge-contact.');

        return self::SUCCESS;
    }
}
