<?php

namespace App\Plugins\DMarket\Catalog\Models;

use App\Licensing\Cert\SignerEndpointBinding;
use App\Plugins\DMarket\Catalog\VendorOffer;
use Illuminate\Database\Eloquent\Model;

/** Embeds the full `SignerEndpointBinding` that arrived with the offer; `verify_status` is separate from the business status. */
class StoredVendorOffer extends Model
{
    public const string VERIFY_VALID = 'valid';

    public const string VERIFY_QUARANTINED = 'quarantined';

    protected $table = 'dmarket_catalog_offers';

    protected $primaryKey = 'content_hash';

    protected $keyType = 'string';

    public $incrementing = false;

    protected $fillable = [
        'content_hash', 'schema_version', 'network_id', 'offer_id',
        'seller_signer_pubkey', 'seller_cert_id', 'signer_endpoint_binding_hash',
        'seller_endpoint_id', 'seller_encryption_pubkey', 'product_id', 'kind',
        'term_days', 'currency', 'amount_minor', 'valid_from', 'valid_until',
        'note', 'signature', 'signer_endpoint_binding_json', 'verify_status', 'missing_refs',
    ];

    protected function casts(): array
    {
        return [
            'signer_endpoint_binding_json' => 'array',
            'missing_refs' => 'array',
        ];
    }

    public function toVendorOffer(): VendorOffer
    {
        return new VendorOffer(
            networkId: $this->network_id,
            offerId: $this->offer_id,
            sellerSignerPubkey: $this->seller_signer_pubkey,
            sellerCertId: $this->seller_cert_id,
            signerEndpointBindingHash: $this->signer_endpoint_binding_hash,
            sellerEndpointId: $this->seller_endpoint_id,
            sellerEncryptionPubkey: $this->seller_encryption_pubkey,
            productId: $this->product_id,
            kind: $this->kind,
            termDays: $this->term_days,
            currency: $this->currency,
            amountMinor: $this->amount_minor,
            validFrom: $this->valid_from,
            validUntil: $this->valid_until,
            note: $this->note,
            signature: $this->signature,
            schemaVersion: $this->schema_version,
        );
    }

    public function toBinding(): SignerEndpointBinding
    {
        return SignerEndpointBinding::fromArray($this->signer_endpoint_binding_json);
    }

    public static function fromVendorOffer(VendorOffer $offer, SignerEndpointBinding $binding, string $verifyStatus, ?array $missingRefs = null): self
    {
        return new self([
            'content_hash' => $offer->offerHash(),
            'schema_version' => $offer->schemaVersion,
            'network_id' => $offer->networkId,
            'offer_id' => $offer->offerId,
            'seller_signer_pubkey' => $offer->sellerSignerPubkey,
            'seller_cert_id' => $offer->sellerCertId,
            'signer_endpoint_binding_hash' => $offer->signerEndpointBindingHash,
            'seller_endpoint_id' => $offer->sellerEndpointId,
            'seller_encryption_pubkey' => $offer->sellerEncryptionPubkey,
            'product_id' => $offer->productId,
            'kind' => $offer->kind,
            'term_days' => $offer->termDays,
            'currency' => $offer->currency,
            'amount_minor' => $offer->amountMinor,
            'valid_from' => $offer->validFrom,
            'valid_until' => $offer->validUntil,
            'note' => $offer->note,
            'signature' => $offer->signature,
            'signer_endpoint_binding_json' => $binding->toArray(),
            'verify_status' => $verifyStatus,
            'missing_refs' => $missingRefs,
        ]);
    }
}
