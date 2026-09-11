<?php

namespace DLabs\DMarketLicensingKit\Catalog;

use App\Licensing\Catalog\CatalogIngestPipeline;
use App\Licensing\Catalog\CatalogTopic;
use App\Licensing\Catalog\CatalogWireCodec;
use App\Licensing\Catalog\ProductDefinition;
use App\Licensing\Catalog\VendorOffer;
use App\Licensing\Cert\SignerEndpointBinding;
use App\Licensing\DomainSeparation;
use App\Licensing\Store\IngestOutcome;
use App\Licensing\Store\IngestResult;
use App\Services\P2pService;
use DLabs\DMarketLicensingKit\KeyVault\UnlockedKey;
use RuntimeException;

/**
 * Orkestrasi publish MarketStore (32-market-catalog-and-discovery.md) —
 * sign → ingest lokal (dogfood, tunduk verifikasi identik buyer) → broadcast
 * `feedAppend()`. Pola sama `LicenseIssuanceService`/`GovernanceIssuanceService`
 * TAPI TANPA `IssuanceJournal` write-ahead — ProductDefinition/VendorOffer
 * content-addressed & tak berantai (beda dari IssuerEvent/AuthorityEvent yang
 * butuh tip/sequence), jadi retry-safe secara alami: publish ulang payload
 * identik menghasilkan content_hash sama → `ingest*()` cukup mendeteksi
 * duplicate, tak perlu barrier idempotency terpisah.
 *
 * `SignerEndpointBinding` DITERIMA sebagai parameter SUDAH ditandatangani
 * (satu signature signer-key — opsi (a), lihat docblock
 * `SignerEndpointBinding`) — service ini TIDAK membangun binding, cuma
 * memakainya. Pemanggil (CatalogPublishOfferCommand) yang membangun+
 * menandatangani binding pakai key sama yang di-unlock utk offer.
 *
 * `feedAppend()` SENDIRI TIDAK men-subscribe node ke topic gossip feed_id
 * (append cuma simpan lokal + broadcast ke siapa pun yang SUDAH subscribe —
 * lihat `daemons/p2p/src/feed.rs::feed_append`) — tanpa `feedSubscribe()`
 * publish di sini tak pernah nyampai ke peer manapun. Dipanggil SEBELUM
 * append tiap publish (idempoten di kernel, `ensure_subscribed`) supaya
 * node publisher juga aktif melayani sync balik ke buyer yang catch-up
 * (lihat `catalog:catch-up`/`CatalogFeedIngestListener`).
 *
 * `feedSubscribe()` di sini SENGAJA tanpa `members` bootstrap (beda dari
 * `catalog:catch-up`/`license:catch-up`, lihat `ResolvesFeedBootstrapMembers`)
 * — penjual adalah PIHAK YANG DI-DIAL (buyer mencantumkan endpoint_id penjual
 * sbg bootstrap saat catch-up, sisi penjual tinggal menerima dial masuk),
 * bukan pihak yang perlu tahu peer lain lebih dulu. `ensure_subscribed`
 * penjual jadi "pulau" di topic SEBELUM ada buyer manapun yang dial itu
 * memang benar & tak masalah — begitu buyer pertama dial masuk, gossip topic
 * jalan dua arah. KALAU nanti field terbukti perlu penjual juga proaktif
 * bootstrap ke penjual lain (multi-seller mesh), lihat `ResolvesFeedBootstrapMembers`
 * dulu sebelum ubah.
 */
final class CatalogPublishService
{
    public function __construct(
        private readonly P2pService $p2p,
        private readonly CatalogIngestPipeline $pipeline,
    ) {}

    public function publishProduct(
        string $productId,
        string $displayName,
        string $description,
        array $availableKinds,
        ?array $allowedTermsDays,
        string $minKernel,
        ?string $maxKernel,
        string $termsVersion,
        string $termsHash,
        string $status,
        int $catalogVersion,
        string $publisherCertId,
        UnlockedKey $publisherKey,
        int $now,
    ): ProductDefinition {
        $unsigned = new ProductDefinition(
            networkId: DomainSeparation::NETWORK_ID,
            productId: $productId,
            displayName: $displayName,
            description: $description,
            availableKinds: $availableKinds,
            allowedTermsDays: $allowedTermsDays,
            minKernel: $minKernel,
            maxKernel: $maxKernel,
            termsVersion: $termsVersion,
            termsHash: $termsHash,
            status: $status,
            catalogVersion: $catalogVersion,
            publishedAt: $now,
            publisherCertId: $publisherCertId,
        );

        $signed = $unsigned->withSignature($publisherKey->sign($unsigned->signingBytes()));

        $result = $this->pipeline->ingestProduct($signed, $now);
        $this->assertPublishable($result, 'ProductDefinition', $productId);

        $feedId = CatalogTopic::feedId(DomainSeparation::NETWORK_ID);
        $this->p2p->feedSubscribe($feedId);
        $this->p2p->feedAppend($feedId, CatalogTopic::APP, CatalogWireCodec::encodeProduct($signed));

        return $signed;
    }

    public function publishOffer(
        string $offerId,
        string $sellerCertId,
        string $productId,
        string $kind,
        ?int $termDays,
        string $currency,
        int $amountMinor,
        int $validFrom,
        int $validUntil,
        ?string $note,
        SignerEndpointBinding $binding,
        UnlockedKey $sellerKey,
        int $now,
    ): VendorOffer {
        $unsigned = new VendorOffer(
            networkId: DomainSeparation::NETWORK_ID,
            offerId: $offerId,
            sellerSignerPubkey: $sellerKey->publicKeyHex,
            sellerCertId: $sellerCertId,
            signerEndpointBindingHash: $binding->contentHash(),
            sellerEndpointId: $binding->endpointId,
            sellerEncryptionPubkey: $binding->encryptionPubkey,
            productId: $productId,
            kind: $kind,
            termDays: $termDays,
            currency: $currency,
            amountMinor: $amountMinor,
            validFrom: $validFrom,
            validUntil: $validUntil,
            note: $note,
        );

        $signed = $unsigned->withSignature($sellerKey->sign($unsigned->signingBytes()));

        $result = $this->pipeline->ingestOffer($signed, $binding, $now);
        $this->assertPublishable($result, 'VendorOffer', $offerId);

        $feedId = CatalogTopic::feedId(DomainSeparation::NETWORK_ID);
        $this->p2p->feedSubscribe($feedId);
        $this->p2p->feedAppend($feedId, CatalogTopic::APP, CatalogWireCodec::encodeOffer($signed, $binding));

        return $signed;
    }

    private function assertPublishable(IngestResult $result, string $objectLabel, string $id): void
    {
        if ($result->outcome === IngestOutcome::Invalid) {
            throw new RuntimeException("{$objectLabel} {$id} ditolak pipeline ingest lokal: {$result->reason}");
        }
        if ($result->outcome === IngestOutcome::Quarantined) {
            throw new RuntimeException("{$objectLabel} {$id} di-quarantine pipeline ingest lokal (missing_refs: {$result->reason}) — cert/produk rujukan belum dikenal lokal.");
        }
    }
}
