<?php

namespace App\Plugins\DMarket\Tests\Concerns;

use App\Commerce\Order\BuyerReplyAddress;
use App\Commerce\Order\Models\OrderRecord;
use App\Commerce\Order\OrderVertical;
use App\KeyVault\UnlockedKey;
use App\Licensing\Capability;
use App\Licensing\Store\AuthorityIngestPipeline;
use App\Licensing\Store\CertResolver;
use App\Licensing\Store\IngestOutcome;
use App\Licensing\Store\RootPolicyResolver;
use App\Licensing\Store\StaticRootPolicyResolver;
use App\Plugins\DMarket\Catalog\CatalogIngestPipeline;
use App\Plugins\DMarket\Catalog\VendorOffer;
use App\Plugins\DMarket\Order\OrderService;
use App\Services\P2pService;
use Mockery;
use Tests\Feature\Licensing\Concerns\BuildsLicenseFixtures;

/**
 * Fixture order yang dipakai bersama test protokol bersama (`OrderServiceTest` di paket DMarket)
 * dan test vertikal lisensi (`App\Plugins\DMarketIssuance\Tests\Feature`) — dipisah saat
 * `OrderServiceTest` dipecah (M0), supaya pemecahan itu tidak menduplikasi ~90 baris
 * penyiapan root policy/cert/katalog di dua berkas.
 */
trait BuildsOrderFixtures
{
    use BuildsCatalogFixtures;
    use BuildsLicenseFixtures;

    protected const int ROOT_EPOCH = 1;

    protected const array ROOT_SEEDS = [1, 2, 3];

    protected const string SELLER_CERT_ID = 'seller-1';

    protected const int SELLER_HOLDER_SEED = 10;

    protected const string SELLER_ENDPOINT = 'seller-endpoint';

    protected const string BUYER_ENDPOINT = 'buyer-endpoint';

    private bool $sellerCertReady = false;

    protected function bootOrderFixtures(): void
    {
        $policy = $this->rootPolicy(self::ROOT_EPOCH, self::ROOT_SEEDS, threshold: 2);
        config(['licensing.root_policy' => [
            'epoch' => self::ROOT_EPOCH,
            'root_keys' => $policy->rootKeys,
            'threshold' => $policy->threshold,
            'valid_from' => $policy->validFrom,
            'valid_until' => $policy->validUntil,
        ]]);

        $this->app->forgetInstance(RootPolicyResolver::class);
        $this->app->singleton(RootPolicyResolver::class, fn () => new StaticRootPolicyResolver([self::ROOT_EPOCH => $policy]));

        $p2p = Mockery::mock(P2pService::class);
        $p2p->shouldReceive('listContacts')->andReturn([
            ['endpoint_id' => self::SELLER_ENDPOINT], ['endpoint_id' => self::BUYER_ENDPOINT],
        ]);
        $p2p->shouldReceive('mailboxSend')->andReturnNull();
        $p2p->shouldReceive('feedSubscribe')->andReturn(['ok' => true]);
        $p2p->shouldReceive('feedAppend')->andReturn(['ok' => true, 'event_id' => 'x', 'seq' => 1]);
        $this->app->instance(P2pService::class, $p2p);
    }

    /** Cert `seller-1` dipakai UTUH sbg publisher katalog (catalog.publish) & signer license (license.*) — satu operational admin, pola MVP dlabsos-core. */
    protected function ensureSellerCertReady(): void
    {
        if ($this->sellerCertReady) {
            return;
        }

        $cert = $this->operationalCert(self::SELLER_CERT_ID, self::SELLER_HOLDER_SEED, [
            Capability::LicenseIssue->value, Capability::LicenseRenew->value,
            Capability::LicenseRevoke->value, Capability::LicenseMigrate->value,
            Capability::CatalogPublish->value,
        ], self::ROOT_EPOCH, self::ROOT_SEEDS);
        $event = $this->certIssueEvent('ae-cert-'.self::SELLER_CERT_ID, 1, null, $cert, CertResolver::TYPE_OPERATIONAL_SIGNER, self::ROOT_EPOCH, self::ROOT_SEEDS);

        $result = $this->app->make(AuthorityIngestPipeline::class)->ingest($event);
        $this->assertSame(IngestOutcome::Valid, $result->outcome, $result->reason ?? '');

        $this->sellerCertReady = true;
    }

    /**
     * Terbitkan ProductDefinition+VendorOffer TERVERIFIKASI langsung ke MarketStore
     * lokal (bypass P2pService::feedAppend, cukup dogfood ingest pipeline) —
     * `OrderService::submit()` (slice 6A) me-resolve offer_id ke sini, BUKAN
     * lagi menerima offer_hash/product_id/dll mentah dari caller.
     */
    protected function publishOffer(string $offerId = 'offer-1', string $productId = 'plugin:foo', string $endpointId = self::SELLER_ENDPOINT): VendorOffer
    {
        $this->ensureSellerCertReady();
        $pipeline = $this->app->make(CatalogIngestPipeline::class);

        $product = $this->productDefinition($productId, self::SELLER_CERT_ID, self::SELLER_HOLDER_SEED);
        $productResult = $pipeline->ingestProduct($product, now: 1000);
        $this->assertContains($productResult->outcome, [IngestOutcome::Valid, IngestOutcome::Duplicate], $productResult->reason ?? '');

        $binding = $this->signerEndpointBinding("binding-{$offerId}", self::SELLER_CERT_ID, self::SELLER_HOLDER_SEED, $endpointId, str_repeat('ee', 32));
        $offer = $this->vendorOffer($offerId, self::SELLER_CERT_ID, self::SELLER_HOLDER_SEED, $binding, $productId);
        $offerResult = $pipeline->ingestOffer($offer, $binding, now: 1000);
        $this->assertSame(IngestOutcome::Valid, $offerResult->outcome, $offerResult->reason ?? '');

        return $offer;
    }

    protected function sellerKey(): UnlockedKey
    {
        return new UnlockedKey('operational-admin', $this->keypair(self::SELLER_HOLDER_SEED)['public_hex'], $this->seedHex(self::SELLER_HOLDER_SEED), 1000);
    }

    protected function buyerKey(int $seed = 20): UnlockedKey
    {
        return new UnlockedKey('buyer', $this->keypair($seed)['public_hex'], $this->seedHex($seed), 1000);
    }

    protected function buyerReplyAddress(): BuyerReplyAddress
    {
        return new BuyerReplyAddress(self::BUYER_ENDPOINT, str_repeat('cc', 32), 5000);
    }

    protected function submitOrder(OrderService $orders, string $offerId = 'offer-1', OrderVertical $vertical = OrderVertical::License): OrderRecord
    {
        $offer = $this->publishOffer($offerId);

        return $orders->submit(
            offerId: $offer->offerId,
            requestedTermDays: null,
            buyerReplyAddress: $this->buyerReplyAddress(),
            buyerNote: null,
            buyerKey: $this->buyerKey(),
            now: 1000,
            vertical: $vertical,
        );
    }
}
