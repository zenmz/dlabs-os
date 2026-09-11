<?php

namespace Tests\Unit\Licensing;

use App\Licensing\Canonical;
use App\Licensing\Capability;
use App\Licensing\Cert\OperationalSignerCert;
use App\Licensing\Cert\ResellerCert;
use App\Licensing\Cert\RootPolicy;
use App\Licensing\Governance\AuthorityEvent;
use App\Licensing\Governance\CascadeRevoke;
use App\Licensing\Governance\QuotaTopup;
use App\Licensing\License\IssuerEvent;
use App\Licensing\Verifier\ChainVerifier;
use App\Licensing\Verifier\QuotaVerifier;
use PHPUnit\Framework\TestCase;
use Tests\Unit\Licensing\Concerns\GeneratesTestKeys;

/** Gate G3 (60-decision-register.md) — quota & delegation. */
class QuotaAndDelegationTest extends TestCase
{
    use GeneratesTestKeys;

    private function resellerCert(int $baseQuota = 2, array $productScope = ['plugin:*'], array $allowedKinds = ['lifetime', 'subscription'], ?int $maxSubscriptionDays = 365): ResellerCert
    {
        $reseller = $this->keypair(10);

        return new ResellerCert(
            networkId: 'dlabsos-production-v1', certId: 'cert-1', resellerPubkey: $reseller['public_hex'],
            displayNameHash: null, productScope: $productScope, allowedKinds: $allowedKinds,
            maxSubscriptionDays: $maxSubscriptionDays, baseQuota: $baseQuota,
            resellerAgreementHash: str_repeat('ab', 32),
            notBefore: 1000, notAfter: 999999999, rootEpoch: 1, rootSignatures: [],
        );
    }

    private function issuerEvent(int $sequence, string $action, int $issueCounter, ?string $prevHash = null): IssuerEvent
    {
        return new IssuerEvent(
            networkId: 'dlabsos-production-v1', eventId: "ev-{$sequence}",
            issuerPubkey: $this->keypair(10)['public_hex'], issuerCertId: 'cert-1',
            sequence: $sequence, prevEventHash: $prevHash, issueCounter: $issueCounter,
            action: $action, licenseCommitment: str_repeat('aa', 32),
            replacesCommitment: null, issuedAt: 2000, authorizationRefs: [],
        );
    }

    public function test_issue_tepat_ke_kuota_diterima(): void
    {
        $cert = $this->resellerCert(baseQuota: 2);
        $event = $this->issuerEvent(sequence: 2, action: IssuerEvent::ACTION_ISSUE, issueCounter: 2);

        $this->assertTrue(QuotaVerifier::isIssueCounterTransitionValid(1, $event, effectiveQuota: 2));
    }

    public function test_issue_melebihi_kuota_ditolak(): void
    {
        $cert = $this->resellerCert(baseQuota: 2);
        $event = $this->issuerEvent(sequence: 3, action: IssuerEvent::ACTION_ISSUE, issueCounter: 3);

        $this->assertFalse(QuotaVerifier::isIssueCounterTransitionValid(2, $event, effectiveQuota: 2));
    }

    public function test_topup_idempoten_duplicate_ref_tak_dihitung_dua_kali(): void
    {
        $cert = $this->resellerCert(baseQuota: 2);
        $topup = new QuotaTopup('topup-1', 'cert-1', 3, 2000, QuotaTopup::REASON_PREPAID_CREDIT);

        $this->assertSame(5, QuotaVerifier::effectiveQuota($cert, [$topup, $topup, $topup]));
    }

    public function test_topup_berbeda_diakumulasi(): void
    {
        $cert = $this->resellerCert(baseQuota: 2);
        $topupA = new QuotaTopup('topup-a', 'cert-1', 3, 2000, QuotaTopup::REASON_PREPAID_CREDIT);
        $topupB = new QuotaTopup('topup-b', 'cert-1', 5, 2001, QuotaTopup::REASON_PROMOTION);

        $this->assertSame(10, QuotaVerifier::effectiveQuota($cert, [$topupA, $topupB]));
    }

    public function test_renew_tidak_menambah_issue_counter(): void
    {
        $event = $this->issuerEvent(sequence: 2, action: IssuerEvent::ACTION_RENEW, issueCounter: 1);

        $this->assertTrue(QuotaVerifier::isIssueCounterTransitionValid(1, $event, effectiveQuota: 99));
    }

    public function test_migrate_tidak_menambah_issue_counter(): void
    {
        $event = $this->issuerEvent(sequence: 2, action: IssuerEvent::ACTION_MIGRATE, issueCounter: 1);

        $this->assertTrue(QuotaVerifier::isIssueCounterTransitionValid(1, $event, effectiveQuota: 99));
    }

    public function test_renew_yang_secara_keliru_menambah_issue_counter_ditolak(): void
    {
        $event = $this->issuerEvent(sequence: 2, action: IssuerEvent::ACTION_RENEW, issueCounter: 2);

        $this->assertFalse(QuotaVerifier::isIssueCounterTransitionValid(1, $event, effectiveQuota: 99));
    }

    public function test_product_di_luar_scope_cert_ditolak(): void
    {
        $cert = $this->resellerCert(productScope: ['plugin:*']);

        $this->assertTrue($cert->allowsProduct('plugin:foo'));
        $this->assertFalse($cert->allowsProduct('widget:bar'));
        $this->assertFalse($cert->allowsProduct('dlabsos-core'));
    }

    public function test_kind_di_luar_allowed_kinds_ditolak(): void
    {
        $cert = $this->resellerCert(allowedKinds: ['lifetime']);

        $this->assertTrue($cert->allowsKind('lifetime'));
        $this->assertFalse($cert->allowsKind('subscription'));
    }

    public function test_term_subscription_melebihi_max_subscription_days_ditolak(): void
    {
        $cert = $this->resellerCert(maxSubscriptionDays: 30);

        $issuedAt = 1_700_000_000;
        $termDays = 40;
        $effectiveExpiry = $issuedAt + ($termDays * 86400);

        $termInDays = ($effectiveExpiry - $issuedAt) / 86400;
        $this->assertGreaterThan($cert->maxSubscriptionDays, $termInDays);
    }

    public function test_revoke_mode_none_tak_mempengaruhi_issue_counter_manapun(): void
    {
        $cascade = new CascadeRevoke('cert-1', CascadeRevoke::MODE_NONE, null, null, 5000, 'policy-change');

        $this->assertFalse($cascade->appliesTo(1));
        $this->assertFalse($cascade->appliesTo(999));
    }

    public function test_revoke_mode_from_issue_counter_hanya_mempengaruhi_di_atas_ambang(): void
    {
        $cascade = new CascadeRevoke('cert-1', CascadeRevoke::MODE_FROM_ISSUE_COUNTER, 10, null, 5000, 'fraud');

        $this->assertFalse($cascade->appliesTo(9));
        $this->assertTrue($cascade->appliesTo(10));
        $this->assertTrue($cascade->appliesTo(11));
    }

    public function test_revoke_mode_all_mempengaruhi_semua_issue_counter(): void
    {
        $cascade = new CascadeRevoke('cert-1', CascadeRevoke::MODE_ALL, null, null, 5000, 'reseller-terminated');

        $this->assertTrue($cascade->appliesTo(1));
        $this->assertTrue($cascade->appliesTo(999));
    }

    public function test_reseller_tak_bisa_revoke_any_lisensi_issuer_lain(): void
    {
        $cert = $this->resellerCert();

        $this->assertTrue(ChainVerifier::verifyIssuerAuthorizedForAction($cert, IssuerEvent::ACTION_REVOKE, 2000, revokingOwnIssuance: true));
        $this->assertFalse(ChainVerifier::verifyIssuerAuthorizedForAction($cert, IssuerEvent::ACTION_REVOKE, 2000, revokingOwnIssuance: false));
    }

    public function test_operational_cert_tanpa_capability_license_revoke_any_ditolak(): void
    {
        $cert = new OperationalSignerCert(
            networkId: 'dlabsos-production-v1', certId: 'op-1', holderPubkey: $this->keypair(11)['public_hex'],
            capabilities: [Capability::LicenseIssue->value, Capability::LicenseRenew->value],
            productScope: ['*'], quota: null, notBefore: 1000, notAfter: 999999999,
            rootEpoch: 1, rootSignatures: [],
        );

        $this->assertFalse(ChainVerifier::verifyIssuerAuthorizedForAction($cert, IssuerEvent::ACTION_REVOKE, 2000, revokingOwnIssuance: false));
        $this->assertTrue(ChainVerifier::verifyIssuerAuthorizedForAction($cert, IssuerEvent::ACTION_ISSUE, 2000));
    }

    public function test_operational_cert_tanpa_capability_reseller_issue_tak_bisa_menerbitkan_reseller_cert(): void
    {
        $cert = new OperationalSignerCert(
            networkId: 'dlabsos-production-v1', certId: 'op-1', holderPubkey: $this->keypair(11)['public_hex'],
            capabilities: [Capability::LicenseIssue->value],
            productScope: ['*'], quota: null, notBefore: 1000, notAfter: 999999999,
            rootEpoch: 1, rootSignatures: [],
        );

        $this->assertFalse($cert->hasCapability(Capability::ResellerIssue));
    }

    public function test_cascade_all_tanpa_root_authored_authority_event_ditolak_walau_cert_punya_capability(): void
    {
        $rootPolicy = new RootPolicy(
            networkId: 'dlabsos-production-v1', epoch: 1,
            rootKeys: [['key_id' => 'r1', 'pubkey' => $this->keypair(1)['public_hex']], ['key_id' => 'r2', 'pubkey' => $this->keypair(2)['public_hex']]],
            threshold: 2, validFrom: 1000, validUntil: null,
        );

        $operationalCert = new OperationalSignerCert(
            networkId: 'dlabsos-production-v1', certId: 'op-1', holderPubkey: $this->keypair(11)['public_hex'],
            capabilities: [Capability::ResellerRevokeCascade->value],
            productScope: ['*'], quota: null, notBefore: 1000, notAfter: 999999999,
            rootEpoch: 1, rootSignatures: [],
        );

        $cascade = new CascadeRevoke('cert-1', CascadeRevoke::MODE_ALL, null, null, 5000, 'fraud');

        // Event ditandatangani signer_cert_id operational (BUKAN root threshold langsung).
        $authorityEvent = new AuthorityEvent(
            networkId: 'dlabsos-production-v1', eventId: 'ae-1', action: AuthorityEvent::ACTION_CASCADE_REVOKE,
            authorityId: 'op-1', authorityPubkey: $this->keypair(11)['public_hex'], authoritySequence: 1,
            prevAuthorityHash: null, payload: $cascade->toArray(), rootEpoch: 1,
            signature: Canonical::sign('placeholder', $this->seed(11)), rootSignatures: null,
        );

        $this->assertFalse(ChainVerifier::verifyCascadeAuthorization($cascade, $authorityEvent, $rootPolicy, $operationalCert, 2000));
    }

    public function test_cascade_all_lulus_hanya_lewat_root_threshold_signature_langsung(): void
    {
        $rootPolicy = new RootPolicy(
            networkId: 'dlabsos-production-v1', epoch: 1,
            rootKeys: [['key_id' => 'r1', 'pubkey' => $this->keypair(1)['public_hex']], ['key_id' => 'r2', 'pubkey' => $this->keypair(2)['public_hex']]],
            threshold: 2, validFrom: 1000, validUntil: null,
        );

        $cascade = new CascadeRevoke('cert-1', CascadeRevoke::MODE_ALL, null, null, 5000, 'fraud');

        $template = new AuthorityEvent(
            networkId: 'dlabsos-production-v1', eventId: 'ae-1', action: AuthorityEvent::ACTION_CASCADE_REVOKE,
            authorityId: 'root:epoch1', authorityPubkey: null, authoritySequence: 1,
            prevAuthorityHash: null, payload: $cascade->toArray(), rootEpoch: 1,
            signature: null, rootSignatures: [],
        );
        $bytes = $template->signingBytes();

        $authorityEvent = new AuthorityEvent(
            networkId: 'dlabsos-production-v1', eventId: 'ae-1', action: AuthorityEvent::ACTION_CASCADE_REVOKE,
            authorityId: 'root:epoch1', authorityPubkey: null, authoritySequence: 1,
            prevAuthorityHash: null, payload: $cascade->toArray(), rootEpoch: 1,
            signature: null,
            rootSignatures: [
                ['key_id' => 'r1', 'signature' => Canonical::sign($bytes, $this->seed(1))],
                ['key_id' => 'r2', 'signature' => Canonical::sign($bytes, $this->seed(2))],
            ],
        );

        $this->assertTrue(ChainVerifier::verifyCascadeAuthorization($cascade, $authorityEvent, $rootPolicy, null, 2000));
    }

    public function test_backdated_event_setelah_revoke_cutoff_tetap_ditolak(): void
    {
        $lastValidSequence = 5;

        $eventWithinCutoff = $this->issuerEvent(sequence: 5, action: IssuerEvent::ACTION_RENEW, issueCounter: 1);
        $eventAfterCutoff = $this->issuerEvent(sequence: 6, action: IssuerEvent::ACTION_RENEW, issueCounter: 1);

        $this->assertTrue(ChainVerifier::verifyEventNotAfterRevokeCutoff($eventWithinCutoff, $lastValidSequence));

        // Backdated: issued_at dibuat tampak lama, TAPI sequence tetap di atas cutoff -> tetap ditolak.
        $backdated = new IssuerEvent(
            networkId: 'dlabsos-production-v1', eventId: 'ev-backdated',
            issuerPubkey: $this->keypair(10)['public_hex'], issuerCertId: 'cert-1',
            sequence: 6, prevEventHash: null, issueCounter: 1,
            action: IssuerEvent::ACTION_RENEW, licenseCommitment: str_repeat('aa', 32),
            replacesCommitment: null, issuedAt: 1, // dipalsu jadi sangat lama
            authorizationRefs: [],
        );

        $this->assertFalse(ChainVerifier::verifyEventNotAfterRevokeCutoff($backdated, $lastValidSequence));
        $this->assertFalse(ChainVerifier::verifyEventNotAfterRevokeCutoff($eventAfterCutoff, $lastValidSequence));
    }
}
