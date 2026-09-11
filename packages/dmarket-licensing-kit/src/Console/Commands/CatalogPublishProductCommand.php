<?php

namespace DLabs\DMarketLicensingKit\Console\Commands;

use App\Licensing\Catalog\ProductDefinition;
use App\Licensing\Store\CertResolver;
use DLabs\DMarketLicensingKit\Catalog\CatalogPublishService;
use DLabs\DMarketLicensingKit\Console\Commands\Concerns\UnlocksKey;
use Illuminate\Console\Command;
use RuntimeException;
use Throwable;

/**
 * `catalog:publish-product` — operational admin menerbitkan ProductDefinition
 * baru/versi baru (32-market-catalog-and-discovery.md). Cert publisher WAJIB
 * punya capability `catalog.publish` (dicek CatalogVerifier saat ingest,
 * bukan di command ini — command cuma sign+kirim).
 */
class CatalogPublishProductCommand extends Command
{
    use UnlocksKey;

    protected $signature = 'catalog:publish-product
        {product-id}
        {display-name}
        {terms-version}
        {terms-hash}
        {--description=}
        {--kind=* : lifetime|subscription, ulangi utk >1 (default: lifetime)}
        {--allowed-term-days=* : hari term subscription yang dijual, wajib kalau --kind=subscription}
        {--min-kernel=0.0.0}
        {--max-kernel=}
        {--status=active : active|retired}
        {--catalog-version=1}
        {--cert-id= : publisher_cert_id (WAJIB, tak ada auto-resolve)}
        {--role= : kosongkan supaya lokasi key diturunkan dari --cert-id}';

    protected $description = 'Operational admin: terbitkan ProductDefinition baru ke MarketStore (tandatangani + siarkan lokal+p2p)';

    public function handle(CatalogPublishService $service): int
    {
        $certId = $this->option('cert-id');
        if ($certId === null || $certId === '') {
            $this->error('--cert-id wajib diisi (tak ada auto-resolve cert dari pubkey key yang di-unlock).');

            return self::FAILURE;
        }

        $kinds = $this->option('kind') ?: ['lifetime'];
        $status = $this->option('status');
        if (! in_array($status, [ProductDefinition::STATUS_ACTIVE, ProductDefinition::STATUS_RETIRED], true)) {
            $this->error("status tak dikenal: {$status} (harus active|retired).");

            return self::FAILURE;
        }

        $allowedTermDays = $this->option('allowed-term-days');
        $allowedTermsDays = $allowedTermDays !== [] ? array_map('intval', $allowedTermDays) : null;

        if (in_array('subscription', $kinds, true) && $allowedTermsDays === null) {
            $this->error('--allowed-term-days wajib diisi (>=1) kalau --kind memuat subscription.');

            return self::FAILURE;
        }

        $now = time();

        try {
            $key = $this->unlockSigningKey($this->option('role'), $certId, CertResolver::TYPE_OPERATIONAL_SIGNER, $now);
        } catch (RuntimeException) {
            return self::FAILURE;
        }

        try {
            $product = $service->publishProduct(
                productId: $this->argument('product-id'),
                displayName: $this->argument('display-name'),
                description: (string) $this->option('description'),
                availableKinds: $kinds,
                allowedTermsDays: $allowedTermsDays,
                minKernel: $this->option('min-kernel'),
                maxKernel: $this->option('max-kernel'),
                termsVersion: $this->argument('terms-version'),
                termsHash: $this->argument('terms-hash'),
                status: $status,
                catalogVersion: (int) $this->option('catalog-version'),
                publisherCertId: $certId,
                publisherKey: $key,
                now: $now,
            );
        } catch (Throwable $e) {
            $this->error("Gagal publish product: {$e->getMessage()}");

            return self::FAILURE;
        }

        $this->info("ProductDefinition diterbitkan: product_id={$product->productId} catalog_version={$product->catalogVersion} content_hash={$product->contentHash()}");

        return self::SUCCESS;
    }
}
