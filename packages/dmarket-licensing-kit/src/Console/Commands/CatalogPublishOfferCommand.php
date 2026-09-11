<?php

namespace DLabs\DMarketLicensingKit\Console\Commands;

use App\Licensing\Cert\SignerEndpointBinding;
use App\Licensing\DomainSeparation;
use App\Licensing\Store\CertResolver;
use DLabs\DMarketLicensingKit\Catalog\CatalogPublishService;
use DLabs\DMarketLicensingKit\Console\Commands\Concerns\UnlocksKey;
use Illuminate\Console\Command;
use RuntimeException;
use Throwable;

/**
 * `catalog:publish-offer` — seller (operational admin ATAU reseller)
 * menerbitkan VendorOffer baru (32-market-catalog-and-discovery.md).
 *
 * `SignerEndpointBinding` cuma butuh SATU signature (signer key — opsi (a),
 * lihat docblock `SignerEndpointBinding`), jadi command ini
 * membangun+menandatangani binding LANGSUNG pakai key yang sama sudah
 * di-unlock utk offer — operator cukup kasih identitas endpoint P2P-nya
 * sendiri (`--binding-endpoint-id`/`--binding-encryption-pubkey`, sama pola
 * `order:submit` menerima `buyer-endpoint-id`/`buyer-encryption-pubkey`
 * manual dari identitas P2P device sendiri), tak perlu siapkan signature
 * manual lagi.
 */
class CatalogPublishOfferCommand extends Command
{
    use UnlocksKey;

    protected $signature = 'catalog:publish-offer
        {offer-id}
        {product-id}
        {currency}
        {amount-minor}
        {kind=lifetime : lifetime|subscription}
        {--term-days= : wajib utk kind=subscription}
        {--note=}
        {--valid-days=365 : offer berlaku dari sekarang sampai N hari ke depan}
        {--cert-id= : seller_cert_id (WAJIB, tak ada auto-resolve)}
        {--role= : kosongkan supaya lokasi key diturunkan dari --cert-id}
        {--binding-id= : SignerEndpointBinding.binding_id (WAJIB)}
        {--binding-endpoint-id= : endpoint_id P2P device seller (WAJIB)}
        {--binding-encryption-pubkey= : X25519 pubkey mailbox seller (WAJIB)}
        {--binding-sequence=1}
        {--binding-not-before=}
        {--binding-not-after=}';

    protected $description = 'Seller: terbitkan VendorOffer baru ke MarketStore (tandatangani + siarkan lokal+p2p)';

    public function handle(CatalogPublishService $service): int
    {
        $certId = $this->option('cert-id');
        if ($certId === null || $certId === '') {
            $this->error('--cert-id wajib diisi (tak ada auto-resolve cert dari pubkey key yang di-unlock).');

            return self::FAILURE;
        }

        $kind = $this->argument('kind');
        $termDays = $this->option('term-days');
        if ($kind === 'subscription' && $termDays === null) {
            $this->error('--term-days wajib diisi utk kind=subscription.');

            return self::FAILURE;
        }

        foreach (['binding-id', 'binding-endpoint-id', 'binding-encryption-pubkey'] as $required) {
            if ($this->option($required) === null) {
                $this->error("--{$required} wajib diisi.");

                return self::FAILURE;
            }
        }

        $now = time();

        try {
            $key = $this->unlockSigningKey($this->option('role'), $certId, CertResolver::TYPE_OPERATIONAL_SIGNER, $now);
        } catch (RuntimeException) {
            return self::FAILURE;
        }

        $notBefore = $this->option('binding-not-before') !== null ? (int) $this->option('binding-not-before') : $now;
        $notAfter = $this->option('binding-not-after') !== null ? (int) $this->option('binding-not-after') : $now + 365 * 86400;

        $unsignedBinding = new SignerEndpointBinding(
            networkId: DomainSeparation::NETWORK_ID,
            bindingId: $this->option('binding-id'),
            signerCertId: $certId,
            signerPubkey: $key->publicKeyHex,
            endpointId: $this->option('binding-endpoint-id'),
            encryptionPubkey: $this->option('binding-encryption-pubkey'),
            bindingSequence: (int) $this->option('binding-sequence'),
            notBefore: $notBefore,
            notAfter: $notAfter,
            signatureBySignerKey: '',
        );
        $binding = new SignerEndpointBinding(
            networkId: DomainSeparation::NETWORK_ID,
            bindingId: $unsignedBinding->bindingId,
            signerCertId: $unsignedBinding->signerCertId,
            signerPubkey: $unsignedBinding->signerPubkey,
            endpointId: $unsignedBinding->endpointId,
            encryptionPubkey: $unsignedBinding->encryptionPubkey,
            bindingSequence: $unsignedBinding->bindingSequence,
            notBefore: $unsignedBinding->notBefore,
            notAfter: $unsignedBinding->notAfter,
            signatureBySignerKey: $key->sign($unsignedBinding->signingBytes()),
        );

        $validDays = (int) $this->option('valid-days');

        try {
            $offer = $service->publishOffer(
                offerId: $this->argument('offer-id'),
                sellerCertId: $certId,
                productId: $this->argument('product-id'),
                kind: $kind,
                termDays: $termDays !== null ? (int) $termDays : null,
                currency: $this->argument('currency'),
                amountMinor: (int) $this->argument('amount-minor'),
                validFrom: $now,
                validUntil: $now + $validDays * 86400,
                note: $this->option('note'),
                binding: $binding,
                sellerKey: $key,
                now: $now,
            );
        } catch (Throwable $e) {
            $this->error("Gagal publish offer: {$e->getMessage()}");

            return self::FAILURE;
        }

        $this->info("VendorOffer diterbitkan: offer_id={$offer->offerId} offer_hash={$offer->offerHash()}");

        return self::SUCCESS;
    }
}
