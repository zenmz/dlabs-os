<?php

namespace App\Licensing\Cert;

use App\Licensing\Canonical;
use App\Licensing\DomainSeparation;
use App\Licensing\SignedStruct;

/**
 * Ikatan signer cert ⇄ endpoint P2P (iroh identity) & X25519 mailbox pubkey.
 * Ditandatangani `signer_pubkey` (satu signature) — bukan lagi dua seperti
 * draft awal 10-trust-chain.md.
 *
 * KEPUTUSAN (user, opsi (a) — lihat docs/00-reference/60-licensing/README.md §"Yang belum
 * ada"/ADR di 10-trust-chain.md & 15-threat-model.md): `signature_by_endpoint_key`
 * DILONGGARKAN jadi opsional/tak diverifikasi. Alasan: private key iroh cuma
 * hidup di daemon Rust — tak ada jalur runtime menghasilkan signature itu
 * tanpa entah menyentuh kernel (dilarang buta-domain) atau membuka API
 * arbitrary-sign (ditolak threat-model). Kepemilikan endpoint_id tetap
 * terbukti SECARA OPERASIONAL saat buyer benar-benar bisa dial/mailbox ke
 * endpoint itu (order gagal terkirim kalau endpoint palsu) — bukan lagi
 * dibuktikan kriptografis di objek binding. Precedent sama sudah dipakai
 * `BuyerReplyAddress` (order protocol) yang membuang signature endpoint-key
 * sbg redundan.
 */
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

    /**
     * Cuma `signatureBySignerKey` yang diverifikasi (lihat docblock kelas —
     * opsi (a)). `signatureByEndpointKey`, kalau ADA, tidak lagi
     * jadi syarat — dibiarkan opsional murni utk kompatibilitas wire lama.
     */
    public function isFullyValid(): bool
    {
        return Canonical::verify($this->signingBytes(), $this->signatureBySignerKey, $this->signerPubkey);
    }

    /** Serialisasi wire — dipakai Catalog slice 6A untuk membungkus binding di envelope offer. */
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
