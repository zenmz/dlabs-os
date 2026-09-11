<?php

namespace Tests\Unit\Licensing;

use App\Licensing\License\Entitlement;
use App\Licensing\License\EntitlementState;
use App\Licensing\License\IssuerEvent;
use App\Licensing\License\LicenseFold;
use App\Licensing\License\LicensePayload;
use PHPUnit\Framework\TestCase;
use Tests\Unit\Licensing\Concerns\GeneratesTestKeys;

/**
 * Pencabutan yang hanya diketahui dari feed publik. Payload privatnya tak
 * pernah tiba — yang tiba cuma event ber-`action=revoke` dengan
 * `replaces_commitment` yang menunjuk payload yang memang dipegang node ini.
 */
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

    public function test_revoke_tanpa_payload_menutup_entitlement(): void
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

    /** Alasan pencabutan hidup di payload privat; begitu ia tiba, ia menang atas sentinel. */
    public function test_payload_yang_menyusul_mengganti_alasan_sentinel(): void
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

    /**
     * Asimetri yang menjadi alasan perbaikan ini sempit: renew menambah hak,
     * jadi renew tanpa payload TIDAK BOLEH memperpanjang apa pun.
     */
    public function test_renew_tanpa_payload_tak_memperpanjang_masa_berlaku(): void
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

    /** Rantai publik disusuri MELEWATI renew yang payload-nya tak dipegang, supaya revoke di belakangnya tetap terlihat. */
    public function test_revoke_di_belakang_renew_tanpa_payload_tetap_menutup(): void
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

    /** Event tanpa payload yang BUKAN milik rantai ini tak boleh mencabut apa pun. */
    public function test_revoke_atas_commitment_asing_tak_menyentuh_lisensi_ini(): void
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

    /** Tanpa payload issue, tak ada syarat yang bisa dibaca — bukan active, bukan revoked. */
    public function test_rantai_tanpa_payload_issue_tetap_absent(): void
    {
        $issue = $this->payload(LicensePayload::TYPE_ISSUE);

        $fold = LicenseFold::fold([
            ['event' => $this->event(1, IssuerEvent::ACTION_ISSUE, $issue->commitment(), null), 'payload' => null],
        ], now: 5000);

        $this->assertSame(EntitlementState::Absent, $fold->state);
    }
}
