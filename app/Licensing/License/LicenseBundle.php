<?php

namespace App\Licensing\License;

use App\Licensing\Cert\OperationalSignerCert;
use App\Licensing\Cert\ResellerCert;
use App\Licensing\Governance\AuthorityEvent;
use App\Licensing\Store\CertResolver;
use App\Licensing\Store\WireCodec;

/**
 * Wadah offline-import: satu IssuerEvent publik + payload privat yang
 * dirujuknya, plus semua bukti yang dibutuhkan Verifier\ChainVerifier
 * untuk memvalidasi TANPA vendor online (30-license-lifecycle.md).
 * Bundle sendiri tidak ditandatangani — integritasnya berasal dari
 * signature masing-masing objek di dalamnya.
 *
 * @phpstan-type CertLike \App\Licensing\Cert\OperationalSignerCert|\App\Licensing\Cert\ResellerCert
 */
final readonly class LicenseBundle
{
    /**
     * @param  IssuerEvent[]  $priorEvents  event issuer sebelumnya yang dirujuk replaces_commitment (untuk fold)
     * @param  CertLike[]  $issuerCertChain
     * @param  AuthorityEvent[]  $authorizationObjects  AuthorityEvent yang dirujuk authorization_refs (top-up, dst)
     * @param  AuthorityEvent[]  $relevantGovernanceEvents  cert-issue/cert-revoke/cascade-revoke yang relevan
     */
    public function __construct(
        public IssuerEvent $event,
        public LicensePayload $payload,
        public array $issuerCertChain,
        public array $authorizationObjects = [],
        public array $relevantGovernanceEvents = [],
        public array $priorEvents = [],
    ) {}

    /**
     * Serialisasi murni (Fase 4, transport mailbox) — TIDAK menandatangani
     * apa pun baru, cuma membekukan field yang sudah signed masing-masing
     * objek di dalamnya. Bundle sendiri tetap tak ditandatangani (lihat
     * docblock kelas) — integritas tiap komponen diverifikasi ulang oleh
     * penerima via `LicenseIngestPipeline`/`AuthorityIngestPipeline`
     * (reuse Fase 0/2), bukan dipercaya dari serialisasi ini.
     */
    public function toArray(): array
    {
        return [
            'event' => self::encodeIssuerEvent($this->event),
            'payload' => $this->payload->toArray(),
            'issuer_cert_chain' => array_map(self::encodeCert(...), $this->issuerCertChain),
            'authorization_objects' => array_map(self::encodeAuthorityEvent(...), $this->authorizationObjects),
            'relevant_governance_events' => array_map(self::encodeAuthorityEvent(...), $this->relevantGovernanceEvents),
            'prior_events' => array_map(self::encodeIssuerEvent(...), $this->priorEvents),
        ];
    }

    public static function fromArray(array $data): self
    {
        return new self(
            event: WireCodec::decodeIssuerEvent($data['event']),
            payload: LicensePayload::fromArray($data['payload']),
            issuerCertChain: array_map(self::decodeCert(...), $data['issuer_cert_chain'] ?? []),
            authorizationObjects: array_map(WireCodec::decodeAuthorityEvent(...), $data['authorization_objects'] ?? []),
            relevantGovernanceEvents: array_map(WireCodec::decodeAuthorityEvent(...), $data['relevant_governance_events'] ?? []),
            priorEvents: array_map(WireCodec::decodeIssuerEvent(...), $data['prior_events'] ?? []),
        );
    }

    private static function encodeIssuerEvent(IssuerEvent $event): array
    {
        return [...$event->payload(), 'signature' => $event->signature];
    }

    private static function encodeAuthorityEvent(AuthorityEvent $event): array
    {
        return [...$event->payload(), 'signature' => $event->signature, 'root_signatures' => $event->rootSignatures];
    }

    /** @return array{cert_type: string, cert: array} pola sama payload cert-issue AuthorityEvent (CertResolver). */
    private static function encodeCert(OperationalSignerCert|ResellerCert $cert): array
    {
        return [
            'cert_type' => CertResolver::certType($cert),
            'cert' => [...$cert->payload(), 'root_signatures' => $cert->rootSignatures],
        ];
    }

    private static function decodeCert(array $entry): OperationalSignerCert|ResellerCert
    {
        $cert = CertResolver::buildFromPayload($entry['cert_type'] ?? null, $entry['cert'] ?? null);
        if ($cert === null) {
            throw new \InvalidArgumentException('LicenseBundle::fromArray — issuer_cert_chain entry tak valid (cert_type/cert hilang).');
        }

        // Rantai cert LISENSI tak pernah memuat release signer — tolak eksplisit
        // (kalau tidak, pelebaran buildFromPayload akan jadi TypeError fatal
        // alih-alih penolakan bersih). Lihat catatan pemisahan jalur di CertResolver.
        if (! $cert instanceof OperationalSignerCert && ! $cert instanceof ResellerCert) {
            throw new \InvalidArgumentException('LicenseBundle::fromArray — cert_type '.($entry['cert_type'] ?? '?').' tidak sah di rantai cert lisensi.');
        }

        return $cert;
    }
}
