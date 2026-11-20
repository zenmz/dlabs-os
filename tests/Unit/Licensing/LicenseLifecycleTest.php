<?php

namespace Tests\Unit\Licensing;

use App\Licensing\License\EntitlementState;
use App\Licensing\License\IssuerEvent;
use App\Licensing\License\LicenseBundle;
use App\Licensing\License\LicenseFold;
use App\Licensing\License\LicensePayload;
use PHPUnit\Framework\TestCase;
use Tests\Unit\Licensing\Concerns\GeneratesTestKeys;

/** Gate G4: license lifecycle and offline fold. */
class LicenseLifecycleTest extends TestCase
{
    use GeneratesTestKeys;

    private function payload(
        string $type,
        string $licenseId = 'lic-1',
        string $kind = LicensePayload::KIND_LIFETIME,
        ?string $nodePubkey = 'nodeA',
        ?int $effectiveExpiry = null,
        ?string $replaces = null,
        int $issuedAt = 2000,
        ?string $reasonCode = null,
        string $salt = 'aa',
    ): LicensePayload {
        return new LicensePayload(
            networkId: 'dlabsos-production-v1', payloadType: $type,
            commitmentSalt: str_repeat($salt, 32), licenseId: $licenseId, productId: 'plugin:foo',
            kind: $kind, nodePubkey: $nodePubkey, issuedAt: $issuedAt,
            effectiveExpiry: $effectiveExpiry, termsHash: str_repeat('cc', 32),
            replacesCommitment: $replaces, orderRefHash: null, reasonCode: $reasonCode,
        );
    }

    private function event(int $sequence, string $action, string $commitment, ?string $prevHash, ?string $replaces, int $issueCounter = 1): IssuerEvent
    {
        $event = new IssuerEvent(
            networkId: 'dlabsos-production-v1', eventId: "ev-{$sequence}-{$action}",
            issuerPubkey: $this->keypair(10)['public_hex'], issuerCertId: 'cert-1',
            sequence: $sequence, prevEventHash: $prevHash, issueCounter: $issueCounter,
            action: $action, licenseCommitment: $commitment, replacesCommitment: $replaces,
            issuedAt: 2000, authorizationRefs: [],
        );

        return $event->withSignature($event->signWith($this->seed(10)));
    }

    public function test_issue_lifetime_yields_active_entitlement(): void
    {
        $payload = $this->payload(LicensePayload::TYPE_ISSUE, kind: LicensePayload::KIND_LIFETIME);
        $event = $this->event(1, IssuerEvent::ACTION_ISSUE, $payload->commitment(), null, null);

        $fold = LicenseFold::fold([['event' => $event, 'payload' => $payload]], now: 999_999_999);

        $this->assertTrue($fold->isActive());
        $this->assertSame(LicensePayload::KIND_LIFETIME, $fold->kind);
    }

    public function test_issue_subscription_active_before_expiry(): void
    {
        $payload = $this->payload(LicensePayload::TYPE_ISSUE, kind: LicensePayload::KIND_SUBSCRIPTION, effectiveExpiry: 3000);
        $event = $this->event(1, IssuerEvent::ACTION_ISSUE, $payload->commitment(), null, null);

        $fold = LicenseFold::fold([['event' => $event, 'payload' => $payload]], now: 2500);

        $this->assertTrue($fold->isActive());
    }

    public function test_subscription_expired_after_effective_expiry(): void
    {
        $payload = $this->payload(LicensePayload::TYPE_ISSUE, kind: LicensePayload::KIND_SUBSCRIPTION, effectiveExpiry: 3000);
        $event = $this->event(1, IssuerEvent::ACTION_ISSUE, $payload->commitment(), null, null);

        $fold = LicenseFold::fold([['event' => $event, 'payload' => $payload]], now: 3001);

        $this->assertSame(EntitlementState::Expired, $fold->state);
    }

    public function test_renew_before_expiry_extends_and_stays_active(): void
    {
        $issuePayload = $this->payload(LicensePayload::TYPE_ISSUE, kind: LicensePayload::KIND_SUBSCRIPTION, effectiveExpiry: 3000);
        $issueEvent = $this->event(1, IssuerEvent::ACTION_ISSUE, $issuePayload->commitment(), null, null);

        $renewPayload = $this->payload(LicensePayload::TYPE_RENEW, kind: LicensePayload::KIND_SUBSCRIPTION, effectiveExpiry: 5000, replaces: $issuePayload->commitment(), issuedAt: 2500, salt: 'bb');
        $renewEvent = $this->event(2, IssuerEvent::ACTION_RENEW, $renewPayload->commitment(), $issueEvent->eventHash(), $issuePayload->commitment());

        $chain = [
            ['event' => $issueEvent, 'payload' => $issuePayload],
            ['event' => $renewEvent, 'payload' => $renewPayload],
        ];

        $this->assertTrue(LicenseFold::fold($chain, now: 2900)->isActive());
        $this->assertTrue(LicenseFold::fold($chain, now: 4900)->isActive());
        $this->assertSame(EntitlementState::Expired, LicenseFold::fold($chain, now: 5001)->state);
    }

    public function test_renew_after_expiry_can_still_reactivate(): void
    {
        $issuePayload = $this->payload(LicensePayload::TYPE_ISSUE, kind: LicensePayload::KIND_SUBSCRIPTION, effectiveExpiry: 3000);
        $issueEvent = $this->event(1, IssuerEvent::ACTION_ISSUE, $issuePayload->commitment(), null, null);

        // renew happens AFTER expiry (issuedAt > 3000)
        $renewPayload = $this->payload(LicensePayload::TYPE_RENEW, kind: LicensePayload::KIND_SUBSCRIPTION, effectiveExpiry: 6000, replaces: $issuePayload->commitment(), issuedAt: 3500, salt: 'bb');
        $renewEvent = $this->event(2, IssuerEvent::ACTION_RENEW, $renewPayload->commitment(), $issueEvent->eventHash(), $issuePayload->commitment());

        $chain = [
            ['event' => $issueEvent, 'payload' => $issuePayload],
            ['event' => $renewEvent, 'payload' => $renewPayload],
        ];

        $this->assertTrue(LicenseFold::fold($chain, now: 5000)->isActive());
    }

    public function test_migrate_replaces_node_pubkey_and_stays_active(): void
    {
        $issuePayload = $this->payload(LicensePayload::TYPE_ISSUE, nodePubkey: 'nodeA');
        $issueEvent = $this->event(1, IssuerEvent::ACTION_ISSUE, $issuePayload->commitment(), null, null);

        $migratePayload = $this->payload(LicensePayload::TYPE_MIGRATE, nodePubkey: 'nodeB', replaces: $issuePayload->commitment(), issuedAt: 2500, salt: 'bb');
        $migrateEvent = $this->event(2, IssuerEvent::ACTION_MIGRATE, $migratePayload->commitment(), $issueEvent->eventHash(), $issuePayload->commitment());

        $fold = LicenseFold::fold([
            ['event' => $issueEvent, 'payload' => $issuePayload],
            ['event' => $migrateEvent, 'payload' => $migratePayload],
        ], now: 5000);

        $this->assertTrue($fold->isActive());
        $this->assertSame('nodeB', $fold->nodePubkey);
        $this->assertTrue($fold->isValidForNode('nodeB'));
        $this->assertFalse($fold->isValidForNode('nodeA'));
    }

    public function test_revoke_makes_entitlement_permanently_revoked(): void
    {
        $issuePayload = $this->payload(LicensePayload::TYPE_ISSUE);
        $issueEvent = $this->event(1, IssuerEvent::ACTION_ISSUE, $issuePayload->commitment(), null, null);

        $revokePayload = $this->payload(LicensePayload::TYPE_REVOKE, replaces: $issuePayload->commitment(), issuedAt: 2500, reasonCode: 'fraud', salt: 'bb');
        $revokeEvent = $this->event(2, IssuerEvent::ACTION_REVOKE, $revokePayload->commitment(), $issueEvent->eventHash(), $issuePayload->commitment());

        $fold = LicenseFold::fold([
            ['event' => $issueEvent, 'payload' => $issuePayload],
            ['event' => $revokeEvent, 'payload' => $revokePayload],
        ], now: 5000);

        $this->assertSame(EntitlementState::Revoked, $fold->state);
        $this->assertSame('fraud', $fold->reasonCode);
        $this->assertFalse($fold->isActive());
    }

    public function test_competing_successor_without_revoke_yields_quarantine(): void
    {
        $issuePayload = $this->payload(LicensePayload::TYPE_ISSUE);
        $issueEvent = $this->event(1, IssuerEvent::ACTION_ISSUE, $issuePayload->commitment(), null, null);

        // "Key used in parallel" scenario: two different renews replace the SAME commitment.
        $renewA = $this->payload(LicensePayload::TYPE_RENEW, replaces: $issuePayload->commitment(), issuedAt: 2500, salt: 'bb');
        $renewB = $this->payload(LicensePayload::TYPE_RENEW, replaces: $issuePayload->commitment(), issuedAt: 2500, salt: 'cc');

        $eventA = $this->event(2, IssuerEvent::ACTION_RENEW, $renewA->commitment(), $issueEvent->eventHash(), $issuePayload->commitment());
        $eventB = $this->event(2, IssuerEvent::ACTION_RENEW, $renewB->commitment(), $issueEvent->eventHash(), $issuePayload->commitment());

        $fold = LicenseFold::fold([
            ['event' => $issueEvent, 'payload' => $issuePayload],
            ['event' => $eventA, 'payload' => $renewA],
            ['event' => $eventB, 'payload' => $renewB],
        ], now: 5000);

        $this->assertSame(EntitlementState::Quarantined, $fold->state);
        $this->assertSame('license-level-fork', $fold->reasonCode);
    }

    public function test_competing_successor_with_privileged_revoke_wins(): void
    {
        $issuePayload = $this->payload(LicensePayload::TYPE_ISSUE);
        $issueEvent = $this->event(1, IssuerEvent::ACTION_ISSUE, $issuePayload->commitment(), null, null);

        $renewA = $this->payload(LicensePayload::TYPE_RENEW, replaces: $issuePayload->commitment(), issuedAt: 2500, salt: 'bb');
        $revokeB = $this->payload(LicensePayload::TYPE_REVOKE, replaces: $issuePayload->commitment(), issuedAt: 2500, reasonCode: 'security', salt: 'cc');

        $eventA = $this->event(2, IssuerEvent::ACTION_RENEW, $renewA->commitment(), $issueEvent->eventHash(), $issuePayload->commitment());
        $eventB = $this->event(2, IssuerEvent::ACTION_REVOKE, $revokeB->commitment(), $issueEvent->eventHash(), $issuePayload->commitment());

        $fold = LicenseFold::fold([
            ['event' => $issueEvent, 'payload' => $issuePayload],
            ['event' => $eventA, 'payload' => $renewA],
            ['event' => $eventB, 'payload' => $revokeB],
        ], now: 5000);

        $this->assertSame(EntitlementState::Revoked, $fold->state);
        $this->assertSame('security', $fold->reasonCode);
    }

    public function test_device_pubkey_mismatch_rejects_entitlement(): void
    {
        $payload = $this->payload(LicensePayload::TYPE_ISSUE, nodePubkey: 'nodeA');
        $event = $this->event(1, IssuerEvent::ACTION_ISSUE, $payload->commitment(), null, null);

        $fold = LicenseFold::fold([['event' => $event, 'payload' => $payload]], now: 5000);

        $this->assertTrue($fold->isValidForNode('nodeA'));
        $this->assertFalse($fold->isValidForNode('nodeSomeoneElse'));
    }

    public function test_absent_when_there_is_no_issue_event_at_all(): void
    {
        $this->assertSame(EntitlementState::Absent, LicenseFold::fold([], now: 5000)->state);
    }

    public function test_idempotency_event_hash_deterministic_for_identical_input(): void
    {
        // Simulates a crash before/after publish: the request repeats with IDENTICAL fields (same request_id at app layer)
        // -> the domain yields a BYTE-IDENTICAL event_hash, so the by-hash journal dedupes without a new sequence.
        $payload = $this->payload(LicensePayload::TYPE_ISSUE);

        $buildEvent = fn () => new IssuerEvent(
            networkId: 'dlabsos-production-v1', eventId: 'ev-fixed-id',
            issuerPubkey: $this->keypair(10)['public_hex'], issuerCertId: 'cert-1',
            sequence: 1, prevEventHash: null, issueCounter: 1,
            action: IssuerEvent::ACTION_ISSUE, licenseCommitment: $payload->commitment(),
            replacesCommitment: null, issuedAt: 2000, authorizationRefs: [],
        );

        $attempt1 = $buildEvent();
        $attempt2 = $buildEvent(); // "retry" setelah crash sebelum sign

        $this->assertSame($attempt1->eventHash(), $attempt2->eventHash());
        $this->assertSame($attempt1->signWith($this->seed(10)), $attempt2->signWith($this->seed(10)));
    }

    public function test_license_bundle_suffices_for_offline_fold_without_external_io(): void
    {
        $payload = $this->payload(LicensePayload::TYPE_ISSUE);
        $event = $this->event(1, IssuerEvent::ACTION_ISSUE, $payload->commitment(), null, null);

        $bundle = new LicenseBundle(
            event: $event,
            payload: $payload,
            issuerCertChain: [],
        );

        // priorEvents is empty here -> the chain is just [main event from the bundle].
        $chain = [['event' => $bundle->event, 'payload' => $bundle->payload]];

        $fold = LicenseFold::fold($chain, now: 5000);

        $this->assertTrue($fold->isActive());
    }

    public function test_dlabsos_core_product_fold_runs_without_dmarket_plugin_code_loaded(): void
    {
        // get_declared_classes() is not a valid proxy: Laravel eager-boots ALL registered package providers on every boot,
        // so package classes are always declared. What matters is the SOURCE dependency direction, not the runtime class table.
        $licensingDir = __DIR__.'/../../../app/Licensing';
        $iterator = new \RecursiveIteratorIterator(new \RecursiveDirectoryIterator($licensingDir, \FilesystemIterator::SKIP_DOTS));

        foreach ($iterator as $file) {
            if ($file->getExtension() !== 'php') {
                continue;
            }

            $this->assertStringNotContainsString(
                'App\\Plugins\\',
                file_get_contents($file->getPathname()),
                "app/Licensing (core) tak boleh depend ke App\\Plugins\\* — ditemukan di {$file}, buktikan independensi aktivasi core.",
            );
        }

        $payload = new LicensePayload(
            networkId: 'dlabsos-production-v1', payloadType: LicensePayload::TYPE_ISSUE,
            commitmentSalt: str_repeat('aa', 32), licenseId: 'core-license',
            productId: 'dlabsos-core', kind: LicensePayload::KIND_LIFETIME,
            nodePubkey: 'nodeCore', issuedAt: 2000, effectiveExpiry: null,
            termsHash: str_repeat('cc', 32), replacesCommitment: null, orderRefHash: null, reasonCode: null,
        );
        $event = $this->event(1, IssuerEvent::ACTION_ISSUE, $payload->commitment(), null, null);

        $fold = LicenseFold::fold([['event' => $event, 'payload' => $payload]], now: 5000);

        $this->assertTrue($fold->isActive());
        $this->assertSame('dlabsos-core', $fold->productId);
    }
}
