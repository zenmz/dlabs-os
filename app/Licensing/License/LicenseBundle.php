<?php

namespace App\Licensing\License;

use App\Licensing\Cert\OperationalSignerCert;
use App\Licensing\Cert\ResellerCert;
use App\Licensing\Governance\AuthorityEvent;
use App\Licensing\Store\CertResolver;
use App\Licensing\Store\WireCodec;

/**
 * Offline-import container: one public IssuerEvent, its private payload, and the proofs ChainVerifier needs; unsigned, each member carries its own signature.
 *
 * @phpstan-type CertLike \App\Licensing\Cert\OperationalSignerCert|\App\Licensing\Cert\ResellerCert
 */
final readonly class LicenseBundle
{
    /**
     * @param  IssuerEvent[]  $priorEvents  earlier issuer events referenced by replaces_commitment (for fold)
     * @param  CertLike[]  $issuerCertChain
     * @param  AuthorityEvent[]  $authorizationObjects  AuthorityEvents referenced by authorization_refs (top-up, etc.)
     * @param  AuthorityEvent[]  $relevantGovernanceEvents  relevant cert-issue/cert-revoke/cascade-revoke events
     */
    public function __construct(
        public IssuerEvent $event,
        public LicensePayload $payload,
        public array $issuerCertChain,
        public array $authorizationObjects = [],
        public array $relevantGovernanceEvents = [],
        public array $priorEvents = [],
    ) {}

    /** Freezes already-signed fields; receivers re-verify each component through the ingest pipelines. */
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

    /** @return array{cert_type: string, cert: array} */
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
            throw new \InvalidArgumentException('LicenseBundle::fromArray — issuer_cert_chain entry is invalid (cert_type/cert missing).');
        }

        // A license cert chain never contains a release signer; reject explicitly instead of a fatal TypeError.
        if (! $cert instanceof OperationalSignerCert && ! $cert instanceof ResellerCert) {
            throw new \InvalidArgumentException('LicenseBundle::fromArray — cert_type '.($entry['cert_type'] ?? '?').' is not allowed in a license cert chain.');
        }

        return $cert;
    }
}
