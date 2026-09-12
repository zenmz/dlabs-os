<?php

namespace Tests\Feature\Licensing\Concerns;

use App\Licensing\Canonical;
use App\Licensing\Cert\OperationalSignerCert;
use App\Licensing\Cert\ReleaseSignerCert;
use App\Licensing\Cert\ResellerCert;
use App\Licensing\Cert\RootPolicy;
use App\Licensing\Cert\SignerEndpointBinding;
use App\Licensing\Governance\AuthorityEvent;
use App\Licensing\License\IssuerEvent;
use App\Licensing\License\LicensePayload;
use App\Licensing\Store\CertResolver;

/** Fixture builder dipakai bersama tests/Feature/Licensing/* — pola sama Fase 0/1 (seed deterministik). */
trait BuildsLicenseFixtures
{
    protected function seedHex(int $n): string
    {
        return str_pad(dechex($n), 64, '0', STR_PAD_LEFT);
    }

    /** @return array{public: string, secret: string, public_hex: string} */
    protected function keypair(int $n): array
    {
        return Canonical::keypairFromSeed($this->seedHex($n));
    }

    /** @param  int[]  $rootSeeds */
    protected function rootPolicy(int $epoch, array $rootSeeds, int $threshold): RootPolicy
    {
        return new RootPolicy(
            networkId: 'dlabsos-production-v1',
            epoch: $epoch,
            rootKeys: array_map(fn (int $n) => ['key_id' => "r{$n}", 'pubkey' => $this->keypair($n)['public_hex']], $rootSeeds),
            threshold: $threshold,
            validFrom: 1000,
            validUntil: null,
        );
    }

    /** @param  int[]  $rootSeeds */
    protected function rootSign(array $rootSeeds, string $signingBytes): array
    {
        return array_map(fn (int $n) => ['key_id' => "r{$n}", 'signature' => Canonical::sign($signingBytes, $this->seedHex($n))], $rootSeeds);
    }

    /** @param  string[]  $capabilities  nilai Capability::value */
    protected function operationalCert(string $certId, int $holderSeed, array $capabilities, int $rootEpoch, array $rootSeeds): OperationalSignerCert
    {
        $template = new OperationalSignerCert(
            'dlabsos-production-v1', $certId, $this->keypair($holderSeed)['public_hex'],
            $capabilities, ['*'], null, 1000, 999999999, $rootEpoch, [],
        );

        return new OperationalSignerCert(
            'dlabsos-production-v1', $certId, $this->keypair($holderSeed)['public_hex'],
            $capabilities, ['*'], null, 1000, 999999999, $rootEpoch,
            $this->rootSign($rootSeeds, $template->signingBytes()),
        );
    }

    protected function resellerCert(string $certId, int $holderSeed, int $baseQuota, int $rootEpoch, array $rootSeeds): ResellerCert
    {
        $template = new ResellerCert(
            'dlabsos-production-v1', $certId, $this->keypair($holderSeed)['public_hex'], null,
            ['*'], ['lifetime', 'subscription'], 365, $baseQuota, str_repeat('ab', 32),
            1000, 999999999, $rootEpoch, [],
        );

        return new ResellerCert(
            'dlabsos-production-v1', $certId, $this->keypair($holderSeed)['public_hex'], null,
            ['*'], ['lifetime', 'subscription'], 365, $baseQuota, str_repeat('ab', 32),
            1000, 999999999, $rootEpoch,
            $this->rootSign($rootSeeds, $template->signingBytes()),
        );
    }

    protected function releaseSignerCert(string $certId, int $holderSeed, int $rootEpoch, array $rootSeeds, array $productScope = ['*']): ReleaseSignerCert
    {
        $template = new ReleaseSignerCert(
            'dlabsos-production-v1', $certId, $this->keypair($holderSeed)['public_hex'],
            $productScope, 1000, 999999999, $rootEpoch, [],
        );

        return new ReleaseSignerCert(
            'dlabsos-production-v1', $certId, $this->keypair($holderSeed)['public_hex'],
            $productScope, 1000, 999999999, $rootEpoch,
            $this->rootSign($rootSeeds, $template->signingBytes()),
        );
    }

    /** AuthorityEvent root-authored action=cert-issue, membungkus cert UTUH (incl. root_signatures). */
    protected function certIssueEvent(
        string $eventId, int $sequence, ?string $prevHash,
        OperationalSignerCert|ResellerCert|ReleaseSignerCert $cert, string $certType, int $rootEpoch, array $rootSeeds,
    ): AuthorityEvent {
        $payload = [
            'cert_type' => $certType,
            'cert' => [...$cert->payload(), 'root_signatures' => $cert->rootSignatures],
        ];

        $template = new AuthorityEvent(
            'dlabsos-production-v1', $eventId, AuthorityEvent::ACTION_CERT_ISSUE, "root:epoch{$rootEpoch}",
            null, $sequence, $prevHash, $payload, $rootEpoch, null, [],
        );

        return new AuthorityEvent(
            'dlabsos-production-v1', $eventId, AuthorityEvent::ACTION_CERT_ISSUE, "root:epoch{$rootEpoch}",
            null, $sequence, $prevHash, $payload, $rootEpoch, null,
            $this->rootSign($rootSeeds, $template->signingBytes()),
        );
    }

    /** AuthorityEvent root-authored action=cert-revoke, payload `{cert_id}` (dibaca CertResolver::isRevoked()). */
    protected function certRevokeEvent(
        string $eventId, string $certId, int $sequence, ?string $prevHash, int $rootEpoch, array $rootSeeds,
    ): AuthorityEvent {
        $payload = ['cert_id' => $certId, 'last_valid_issuer_sequence' => 0];

        $template = new AuthorityEvent(
            'dlabsos-production-v1', $eventId, AuthorityEvent::ACTION_CERT_REVOKE, "root:epoch{$rootEpoch}",
            null, $sequence, $prevHash, $payload, $rootEpoch, null, [],
        );

        return new AuthorityEvent(
            'dlabsos-production-v1', $eventId, AuthorityEvent::ACTION_CERT_REVOKE, "root:epoch{$rootEpoch}",
            null, $sequence, $prevHash, $payload, $rootEpoch, null,
            $this->rootSign($rootSeeds, $template->signingBytes()),
        );
    }

    protected function certResolver(): CertResolver
    {
        return new CertResolver;
    }

    protected function issuerEvent(
        int $issuerHolderSeed, string $issuerCertId, int $sequence, ?string $prevHash,
        string $action, int $issueCounter, LicensePayload $payload, ?string $replaces = null,
        array $authorizationRefs = [], int $issuedAt = 2000, ?string $eventId = null,
    ): IssuerEvent {
        $event = new IssuerEvent(
            networkId: 'dlabsos-production-v1',
            eventId: $eventId ?? uniqid('ev-', true),
            issuerPubkey: $this->keypair($issuerHolderSeed)['public_hex'],
            issuerCertId: $issuerCertId,
            sequence: $sequence,
            prevEventHash: $prevHash,
            issueCounter: $issueCounter,
            action: $action,
            licenseCommitment: $payload->commitment(),
            replacesCommitment: $replaces,
            issuedAt: $issuedAt,
            authorizationRefs: $authorizationRefs,
        );

        return $event->withSignature($event->signWith($this->seedHex($issuerHolderSeed)));
    }

    /**
     * `$endpoint` opaque (endpoint_id P2P device seller) — opsi (a)
     * (lihat docblock `SignerEndpointBinding`) berarti ia tak harus
     * pubkey ed25519 nyata, cuma `signatureBySignerKey` yang diverifikasi.
     * Boleh `int` (holder seed — dipakai fixture lama yang derive pubkey
     * lewat `keypair()`) ATAU `string` (endpoint_id opaque langsung).
     */
    protected function signerEndpointBinding(
        string $bindingId, string $signerCertId, int $signerHolderSeed, int|string $endpoint,
        string $encryptionPubkey, int $notBefore = 1000, int $notAfter = 999999999,
    ): SignerEndpointBinding {
        $signerPubkey = $this->keypair($signerHolderSeed)['public_hex'];
        $endpointId = is_int($endpoint) ? $this->keypair($endpoint)['public_hex'] : $endpoint;

        $unsigned = new SignerEndpointBinding(
            'dlabsos-production-v1', $bindingId, $signerCertId, $signerPubkey, $endpointId,
            $encryptionPubkey, 1, $notBefore, $notAfter, '',
        );

        return new SignerEndpointBinding(
            'dlabsos-production-v1', $bindingId, $signerCertId, $signerPubkey, $endpointId,
            $encryptionPubkey, 1, $notBefore, $notAfter,
            Canonical::sign($unsigned->signingBytes(), $this->seedHex($signerHolderSeed)),
        );
    }

    protected function licensePayload(
        string $type, string $licenseId, string $productId = 'plugin:foo',
        ?string $nodePubkey = 'nodeA', ?string $replaces = null, string $salt = 'aa', int $issuedAt = 2000,
    ): LicensePayload {
        return new LicensePayload(
            networkId: 'dlabsos-production-v1', payloadType: $type,
            commitmentSalt: str_repeat($salt, 32), licenseId: $licenseId, productId: $productId,
            kind: LicensePayload::KIND_LIFETIME, nodePubkey: $nodePubkey, issuedAt: $issuedAt,
            effectiveExpiry: null, termsHash: str_repeat('cc', 32), replacesCommitment: $replaces,
            orderRefHash: null, reasonCode: null,
        );
    }
}
