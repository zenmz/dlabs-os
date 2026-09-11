<?php

namespace App\Console\Commands;

use App\Commerce\Order\Models\OrderRecord;
use App\Commerce\Order\OrderVertical;
use App\Marketplace\Order\ContactStore;
use Illuminate\Console\Command;

/**
 * `market:order:show` — daftar/rincian pesanan barang fisik di node ini.
 *
 * Menampilkan **komitmen** alamat (hash), bukan alamatnya, kecuali diminta eksplisit
 * dengan `--reveal-contact`: PII tak boleh muncul hanya karena seseorang mengetik
 * "show".
 */
class MarketOrderShowCommand extends Command
{
    protected $signature = 'market:order:show
        {order-id? : kosong = daftar semua pesanan barang fisik}
        {--reveal-contact : tampilkan isi alamat, bukan cuma komitmennya}';

    protected $description = 'Tampilkan pesanan barang fisik beserta status & sengketanya';

    public function handle(ContactStore $contacts): int
    {
        $orderId = $this->argument('order-id');

        if ($orderId === null) {
            return $this->daftar();
        }

        $rows = OrderRecord::query()
            ->where('order_id', $orderId)
            ->where('vertical', OrderVertical::Marketplace->value)
            ->get();

        if ($rows->isEmpty()) {
            $this->line('Pesanan barang fisik tak ditemukan.');

            return self::SUCCESS;
        }

        foreach ($rows as $record) {
            $this->line("<info>{$record->role}</info> · status <comment>{$record->status}</comment> · lawan ".substr((string) $record->counterparty_endpoint_id, 0, 12).'…');

            if ($record->accepted_json) {
                $a = $record->accepted_json;
                $this->line("  harga barang : {$a['currency']} ".number_format($a['item_minor'], 0, ',', '.'));
                $this->line("  ongkir       : {$a['currency']} ".number_format($a['shipping_minor'], 0, ',', '.'));
            }

            $fulfillment = (array) ($record->fulfillment_json ?? []);
            if (isset($fulfillment['shipment'])) {
                $s = $fulfillment['shipment'];
                $this->line('  dikirim      : '.($s['carrier'] ?? 'tanpa kurir').' '.($s['tracking_ref'] ?? '(tanpa resi)'));
                $this->line('  komitmen alamat: '.substr((string) $s['contact_hash'], 0, 16).'…');
            }
            foreach ($fulfillment['disputes'] ?? [] as $note) {
                $this->line("  sengketa     : {$note['kind']} oleh {$note['by_role']} — {$note['reason_code']}");
            }

            $contact = $contacts->find($record->order_id, $record->role);
            if ($contact !== null) {
                $this->line('  alamat       : '.($this->option('reveal-contact')
                    ? implode(' / ', (array) $contact->address_lines).' — '.$contact->recipient_name.' '.$contact->phone
                    : '[disembunyikan, pakai --reveal-contact]').
                    ($contact->purge_after ? ' · dibuang setelah '.date('Y-m-d', (int) $contact->purge_after) : ''));
            }
        }

        foreach ($rows as $record) {
            if (in_array($record->status, ['received', 'disputed'], true) && $record->receipt_issued_at === null) {
                $this->newLine();
                $this->line("Pesanan ini sudah berujung tapi belum kamu saksikan: php artisan market:receipt:issue {$record->order_id}");
                break;
            }
        }

        $this->newLine();
        $this->warn('Pembayaran manual di luar sistem: pihak yang membayar lebih dulu menanggung risiko penuh.');
        $this->warn('Sengketa DICATAT, bukan diputus — tak ada penahanan dana, pembatalan, atau pemenang.');

        return self::SUCCESS;
    }

    private function daftar(): int
    {
        $rows = OrderRecord::query()->where('vertical', OrderVertical::Marketplace->value)->get();

        if ($rows->isEmpty()) {
            $this->line('Belum ada pesanan barang fisik di node ini.');

            return self::SUCCESS;
        }

        $this->table(
            ['ORDER', 'PERAN', 'STATUS', 'LAWAN'],
            $rows->map(fn (OrderRecord $r) => [
                substr($r->order_id, 0, 8).'…', $r->role, $r->status, substr((string) $r->counterparty_endpoint_id, 0, 12).'…',
            ])->all(),
        );

        return self::SUCCESS;
    }
}
