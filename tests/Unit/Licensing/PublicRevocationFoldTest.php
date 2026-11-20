<?php

namespace Tests\Unit\Licensing;

use App\Licensing\License\Entitlement;
use App\Licensing\License\EntitlementState;
use App\Licensing\License\IssuerEvent;
use App\Licensing\License\LicenseFold;
use App\Licensing\License\LicensePayload;
use PHPUnit\Framework\TestCase;
use Tests\Unit\Licensing\Concerns\GeneratesTestKeys;

/** Revocation known only from the public feed: the private payload never arrived, only an `action=revoke` event whose `replaces_commitment` points at a payload this node holds. */
class PublicRevocationFoldTest extends TestCase
{
    use GeneratesTestKeys;

    private function payload(
        string $type,
        ?string $replaces = null,
        string $salt = 'aa',
        string $kind = LicensePayload::KIND_LIFETIME,
        ?int $effectiveExpiry = null,
    ): LicensePayload {
        return new LicensePayload(
            networkId: 'dlabsos-production-v1', payloadType: $type,
            commitmentSalt: str_repeat($salt, 32), licenseId: 'lic-1', productId: 'plugin:foo',
            kind: $kind, nodePubkey: 'nodeA', issuedAt: 2000,
            effectiveExpiry: $effectiveExpiry, termsHash: str_repeat('cc', 32),
            replacesCommitment: $replaces, orderRefHash: null, reasonCode: null,
        );
    }

    private function event(int $sequence, string $action, string $commitment, ?string $replaces): IssuerEvent
    {
        $event = new IssuerEvent(
            networkId: 'dlabsos-production-v1', eventId: "ev-{$sequence}-{$action}",
            issuerPubkey: $this->keypair(10)['public_hex'], issuerCertId: 'cert-1',
            sequence: $sequence, prevEventHash: null, issueCounter: 1,
            action: $action, licenseCommitment: $commitment, replacesCommitment: $replaces,
            issuedAt: 2000, authorizationRefs: [],
        );

        return $event->withSignature($event->signWith($this->seed(10)));
    }

    public function test_revoke_without_payload_closes_entitlement(): void
    {
        $issue = $this->payload(LicensePayload::TYPE_ISSUE);
        $revoke = $this->payload(LicensePayload::TYPE_REVOKE, replaces: $issue->commitment(), salt: 'bb');

        $fold = LicenseFold::fold([
            ['event' => $this->event(1, IssuerEvent::ACTION_ISSUE, $issue->commitment(), null), 'payload' => $issue],
            ['event' => $this->event(2, IssuerEvent::ACTION_REVOKE, $revoke->commitment(), $issue->commitment()), 'payload' => null],
        ], now: 5000);

        $this->assertSame(EntitlementState::Revoked, $fold->state);
        $this->assertSame(Entitlement::REASON_REVOKED_FEED_ONLY, $fold->reasonCode);
    }

    /** The revocation reason lives in the private payload; once it arrives it wins over the sentinel. */
    public function test_payload_arriving_later_replaces_sentinel_reason(): void
    {
        $issue = $this->payload(LicensePayload::TYPE_ISSUE);
        $revoke = new LicensePayload(
            networkId: 'dlabsos-production-v1', payloadType: LicensePayload::TYPE_REVOKE,
            commitmentSalt: str_repeat('bb', 32), licenseId: 'lic-1', productId: 'plugin:foo',
            kind: LicensePayload::KIND_LIFETIME, nodePubkey: 'nodeA', issuedAt: 2000,
            effectiveExpiry: null, termsHash: str_repeat('cc', 32),
            replacesCommitment: $issue->commitment(), orderRefHash: null, reasonCode: 'chargeback',
        );

        $fold = LicenseFold::fold([
            ['event' => $this->event(1, IssuerEvent::ACTION_ISSUE, $issue->commitment(), null), 'payload' => $issue],
            ['event' => $this->event(2, IssuerEvent::ACTION_REVOKE, $revoke->commitment(), $issue->commitment()), 'payload' => $revoke],
        ], now: 5000);

        $this->assertSame('chargeback', $fold->reasonCode);
    }

    // renew grants rights, so a renew without payload MUST NOT extend anything.
    public function test_renew_without_payload_does_not_extend_validity(): void
    {
        $issue = $this->payload(LicensePayload::TYPE_ISSUE, kind: LicensePayload::KIND_SUBSCRIPTION, effectiveExpiry: 3000);
        $renew = $this->payload(LicensePayload::TYPE_RENEW, replaces: $issue->commitment(), salt: 'bb',
            kind: LicensePayload::KIND_SUBSCRIPTION, effectiveExpiry: 9000);

        $chain = [
            ['event' => $this->event(1, IssuerEvent::ACTION_ISSUE, $issue->commitment(), null), 'payload' => $issue],
            ['event' => $this->event(2, IssuerEvent::ACTION_RENEW, $renew->commitment(), $issue->commitment()), 'payload' => null],
        ];

        $fold = LicenseFold::fold($chain, now: 5000);

        $this->assertSame(EntitlementState::Expired, $fold->state);
        $this->assertSame(3000, $fold->effectiveExpiry);
    }

    /** The public chain is walked THROUGH a renew whose payload is not held, so a revoke behind it stays visible. */
    public function test_revoke_behind_payloadless_renew_still_closes(): void
    {
        $issue = $this->payload(LicensePayload::TYPE_ISSUE);
        $renew = $this->payload(LicensePayload::TYPE_RENEW, replaces: $issue->commitment(), salt: 'bb');
        $revoke = $this->payload(LicensePayload::TYPE_REVOKE, replaces: $renew->commitment(), salt: 'cc');

        $fold = LicenseFold::fold([
            ['event' => $this->event(1, IssuerEvent::ACTION_ISSUE, $issue->commitment(), null), 'payload' => $issue],
            ['event' => $this->event(2, IssuerEvent::ACTION_RENEW, $renew->commitment(), $issue->commitment()), 'payload' => null],
            ['event' => $this->event(3, IssuerEvent::ACTION_REVOKE, $revoke->commitment(), $renew->commitment()), 'payload' => null],
        ], now: 5000);

        $this->assertSame(EntitlementState::Revoked, $fold->state);
    }

    /** An event without payload that is NOT part of this chain must not revoke anything. */
    public function test_revoke_of_foreign_commitment_does_not_touch_this_license(): void
    {
        $issue = $this->payload(LicensePayload::TYPE_ISSUE);
        $asing = $this->payload(LicensePayload::TYPE_ISSUE, salt: 'dd');
        $revoke = $this->payload(LicensePayload::TYPE_REVOKE, replaces: $asing->commitment(), salt: 'bb');

        $fold = LicenseFold::fold([
            ['event' => $this->event(1, IssuerEvent::ACTION_ISSUE, $issue->commitment(), null), 'payload' => $issue],
            ['event' => $this->event(2, IssuerEvent::ACTION_REVOKE, $revoke->commitment(), $asing->commitment()), 'payload' => null],
        ], now: 5000);

        $this->assertTrue($fold->isActive());
    }

    /** Without the issue payload no condition is readable: neither active nor revoked. */
    public function test_chain_without_issue_payload_stays_absent(): void
    {
        $issue = $this->payload(LicensePayload::TYPE_ISSUE);

        $fold = LicenseFold::fold([
            ['event' => $this->event(1, IssuerEvent::ACTION_ISSUE, $issue->commitment(), null), 'payload' => null],
        ], now: 5000);

        $this->assertSame(EntitlementState::Absent, $fold->state);
    }
}
