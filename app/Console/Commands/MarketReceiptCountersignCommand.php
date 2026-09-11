<?php

namespace App\Console\Commands;

use App\Marketplace\Reputation\ReputationService;
use App\Marketplace\Store\ReputationStore;
use DLabs\DMarketLicensingKit\Console\Commands\Concerns\UnlocksKey;
use DLabs\DMarketLicensingKit\KeyVault\KeyEnvelope;
use Illuminate\Console\Command;
use Throwable;

/**
 * `market:receipt:countersign` — akui bahwa transaksi yang disaksikan itu memang
 * terjadi.
 *
 * Yang kamu tandatangani adalah **keberadaan transaksinya**, bukan persetujuan atas
 * nilainya. Menolak menandatangani adalah hakmu; yang tak bisa kamu lakukan adalah
 * membuat kesaksian itu hilang — ia tetap tersimpan sebagai klaim di node yang
 * sudah menerimanya.
 */
class MarketReceiptCountersignCommand extends Command
{
    use UnlocksKey;

    protected $signature = 'market:receipt:countersign
        {receipt-id}
        {--as=seller : peranmu di pesanan itu (buyer|seller) — menentukan key mana yang dibuka}';

    protected $description = 'Akui kesaksian transaksi yang ditujukan kepadamu';

    public function handle(ReputationService $reputation, ReputationStore $store): int
    {
        $now = time();
        $role = (string) $this->option('as');

        if (! in_array($role, ['buyer', 'seller'], true)) {
            $this->error('--as hanya boleh buyer atau seller.');

            return self::FAILURE;
        }

        $receiptId = (string) $this->argument('receipt-id');
        if ($store->byReceiptId($receiptId) === null) {
            $this->error('Kesaksian tak ditemukan di node ini.');

            return self::FAILURE;
        }

        try {
            $key = $this->unlockRoleKey($role === 'seller' ? KeyEnvelope::ROLE_MERCHANT : KeyEnvelope::ROLE_BUYER, $now);
        } catch (Throwable) {
            return self::FAILURE;
        }

        try {
            $receipt = $reputation->countersign($receiptId, $key, $now);
        } catch (Throwable $e) {
            $this->error('Gagal mengakui kesaksian: '.$e->getMessage());

            return self::FAILURE;
        }

        $this->info('Kesaksian diakui — sekarang berbobot penuh di jaringan yang mengenal kalian berdua.');
        $this->line('Terkirim balik ke penyaksi & terbit di feed-mu sendiri: '.$receipt->receiptId);

        return self::SUCCESS;
    }
}
