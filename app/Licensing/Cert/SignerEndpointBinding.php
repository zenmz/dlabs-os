<?php

namespace App\Licensing\Cert;

use App\Licensing\Canonical;
use App\Licensing\DomainSeparation;
use App\Licensing\SignedStruct;

/** Binds a signer cert to a P2P endpoint and X25519 mailbox pubkey; `signature_by_endpoint_key` is optional and unverified because the iroh private key lives only in the Rust daemon. */
final readonly class SignerEndpointBinding extends SignedStruct
{
    public function __construct(
        public string $networkId,
        public string $bindingId,
        public string $signerCertId,
        public string $signerPubkey,
        public string $endpointId,
        public string $encryptionPubkey,
        public int $bindingSequence,
        public int $notBefore,
        public int $notAfter,
        public string $signatureBySignerKey,
        public ?string $signatureByEndpointKey = null,
        public int $schemaVersion = DomainSeparation::SCHEMA_VERSION,
    ) {}

    public function objectType(): string
    {
        return DomainSeparation::OBJECT_SIGNER_ENDPOINT_BINDING;
    }

    public function payload(): array
    {
        return [
            'schema_version' => $this->schemaVersion,
            'network_id' => $this->networkId,
            'binding_id' => $this->bindingId,
            'signer_cert_id' => $this->signerCertId,
            'signer_pubkey' => $this->signerPubkey,
            'endpoint_id' => $this->endpointId,
            'encryption_pubkey' => $this->encryptionPubkey,
            'binding_sequence' => $this->bindingSequence,
            'not_before' => $this->notBefore,
            'not_after' => $this->notAfter,
        ];
    }

    public function isValidAt(int $timestamp): bool
    {
        return $timestamp >= $this->notBefore && $timestamp <= $this->notAfter;
    }

    /** Only `signatureBySignerKey` is verified. */
    public function isFullyValid(): bool
    {
        return Canonical::verify($this->signingBytes(), $this->signatureBySignerKey, $this->signerPubkey);
    }

    /** Wire form, used to wrap the binding in an offer envelope. */
    public function toArray(): array
    {
        return [
            ...$this->payload(),
            'signature_by_signer_key' => $this->signatureBySignerKey,
            'signature_by_endpoint_key' => $this->signatureByEndpointKey,
        ];
    }

    public static function fromArray(array $data): self
    {
        return new self(
            networkId: $data['network_id'],
            bindingId: $data['binding_id'],
            signerCertId: $data['signer_cert_id'],
            signerPubkey: $data['signer_pubkey'],
            endpointId: $data['endpoint_id'],
            encryptionPubkey: $data['encryption_pubkey'],
            bindingSequence: $data['binding_sequence'],
            notBefore: $data['not_before'],
            notAfter: $data['not_after'],
            signatureBySignerKey: $data['signature_by_signer_key'],
            signatureByEndpointKey: $data['signature_by_endpoint_key'] ?? null,
            schemaVersion: $data['schema_version'],
        );
    }
}
