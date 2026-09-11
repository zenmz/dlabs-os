<?php

namespace App\Console\Commands;

use App\Commerce\Order\Models\OrderRecord;
use App\Marketplace\Reputation\ReputationService;
use App\Marketplace\Reputation\TradeReceipt;
use DLabs\DMarketLicensingKit\Console\Commands\Concerns\UnlocksKey;
use DLabs\DMarketLicensingKit\KeyVault\KeyEnvelope;
use Illuminate\Console\Command;
use Throwable;

/**
 * `market:receipt:issue` — terbitkan kesaksian atas transaksi yang sudah berujung.
 *
 * Kesaksianmu baru berbobot penuh setelah lawan transaksi ikut menandatanganinya.
 * Kalau ia tak menanggapi, kesaksianmu tetap tersimpan & tampil sebagai klaim —
 * sistem tak bisa memaksa siapa pun mengakui, dan tak berpura-pura bisa.
 */
class MarketReceiptIssueCommand extends Command
{
    use UnlocksKey;

    protected $signature = 'market:receipt:issue
        {order-id}
        {--outcome=completed : completed|disputed|cancelled}
        {--rating= : 1..5 (opsional)}
        {--note= : catatan; yang beredar hanya hash-nya, teksnya dikirim privat}';

    protected $description = 'Terbitkan kesaksian (TradeReceipt) atas pesanan yang sudah berujung';

    public function handle(ReputationService $reputation): int
    {
        $now = time();
        $orderId = (string) $this->argument('order-id');

        $record = OrderRecord::query()->where('order_id', $orderId)->first();
        if ($record === null) {
            $this->error('Pesanan tak ditemukan di node ini.');

            return self::FAILURE;
        }

        try {
            $key = $this->unlockRoleKey(
                $record->role === 'seller' ? KeyEnvelope::ROLE_MERCHANT : KeyEnvelope::ROLE_BUYER, $now
            );
        } catch (Throwable) {
            return self::FAILURE;
        }

        $rating = $this->option('rating');

        try {
            $receipt = $reputation->issue(
                orderId: $orderId,
                outcome: (string) $this->option('outcome'),
                rating: $rating === null ? null : (int) $rating,
                noteText: $this->option('note'),
                key: $key,
                now: $now,
            );
        } catch (Throwable $e) {
            $this->error('Gagal menerbitkan kesaksian: '.$e->getMessage());

            return self::FAILURE;
        }

        $this->info("Kesaksian terbit: {$receipt->receiptId} ({$receipt->outcome}".
            ($receipt->rating ? ", rating {$receipt->rating}" : '').')');
        $this->line('Terkirim ke lawan transaksi & terbit di feed-mu sendiri.');
        $this->warn('Bobotnya masih NOL sampai lawan transaksi ikut menandatangani — sampai itu ia tampil sebagai klaim sepihak.');
        $this->line('Outcome yang dikenal: '.implode(', ', TradeReceipt::KNOWN_OUTCOMES));

        return self::SUCCESS;
    }
}
