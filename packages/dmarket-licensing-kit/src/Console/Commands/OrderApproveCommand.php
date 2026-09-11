<?php

namespace DLabs\DMarketLicensingKit\Console\Commands;

use App\Licensing\Store\CertResolver;
use DLabs\DMarketLicensingKit\Console\Commands\Concerns\UnlocksKey;
use DLabs\DMarketLicensingKit\Order\LicenseOrderService;
use Illuminate\Console\Command;
use RuntimeException;
use Throwable;

/**
 * `order:approve` — seller memverifikasi pembayaran (manual, di luar sistem)
 * lalu approve: menerbitkan IssuerEvent lewat `LicenseIssuanceService::issue()`
 * (Fase 3, reuse, orderRefHash=order_id) + kirim OrderApproved+LicenseBundle.
 * Idempoten — panggil ulang order yang sudah approved/delivered TIDAK
 * menerbitkan event kedua (lihat `LicenseOrderService::approve()`).
 */
class OrderApproveCommand extends Command
{
    use UnlocksKey;

    protected $signature = 'order:approve
        {order-id}
        {--cert-id= : issuer_cert_id milik key ini (WAJIB, tak ada auto-resolve)}
        {--role= : kosongkan supaya lokasi key diturunkan dari --cert-id}';

    protected $description = 'Seller: approve order (verifikasi pembayaran manual sudah dilakukan) + terbitkan lisensi';

    public function handle(LicenseOrderService $orders): int
    {
        $certId = $this->option('cert-id');
        if ($certId === null || $certId === '') {
            $this->error('--cert-id wajib diisi (tak ada auto-resolve cert dari pubkey key yang di-unlock).');

            return self::FAILURE;
        }

        $now = time();

        try {
            $key = $this->unlockSigningKey($this->option('role'), $certId, CertResolver::TYPE_OPERATIONAL_SIGNER, $now);
        } catch (RuntimeException) {
            return self::FAILURE;
        }

        try {
            $record = $orders->approve(
                orderId: $this->argument('order-id'),
                issuerCertId: $certId,
                sellerKey: $key,
                now: $now,
            );
        } catch (Throwable $e) {
            $this->error("Gagal approve order: {$e->getMessage()}");

            return self::FAILURE;
        }

        $this->info("Order {$record->order_id} status: {$record->status}");
        if ($record->license_id !== null) {
            $this->line("license_id: {$record->license_id}");
            $this->line("license_event_hash: {$record->license_event_hash}");
        }

        return self::SUCCESS;
    }
}
