<?php

namespace App\Licensing\License;

use App\Licensing\Cert\ProductScope;
use App\Licensing\Governance\CascadeRevoke;

/**
 * Effective entitlement fold — urutan WAJIB dari
 * 30-license-lifecycle.md §"Effective entitlement fold":
 *   1. ambil valid `issue`
 *   2. ikuti `replaces_commitment` secara linear
 *   3. successor kompetisi: governance cascade / operational-admin `revoke`
 *      menang atas successor lain; selain itu tandai license-level-fork,
 *      quarantine (admin terbitkan replacement license id setelah audit)
 *   4. terapkan renew/migrate/revoke tersisa
 *   5. terapkan cascade revoke dari governance
 *   6. cek product/node/expiry terhadap runtime context
 *
 * LicenseFold TIDAK memverifikasi signature/cert/quota — itu tanggung
 * jawab Verifier\ChainVerifier. Fold hanya jalan atas event+payload yang
 * SUDAH dinyatakan valid, sehingga bisa dites/dipakai murni offline dari
 * satu LicenseBundle tanpa I/O jaringan (gate G4).
 *
 * `payload` boleh null: event publik yang payload privatnya tak dimiliki node
 * ini. Yang boleh diambil dari entri seperti itu HANYA pencabutan, karena
 * hanya pencabutan yang gagal ke arah berbahaya kalau terlewat — renew dan
 * migrate menambah hak, dan nilai barunya cuma ada di payload.
 */
final class LicenseFold
{
    /**
     * @param  array<int, array{event: IssuerEvent, payload: ?LicensePayload}>  $chain  semua event+payload utk SATU license_id
     * @param  CascadeRevoke[]  $cascadeRevokes  cascade revoke governance yang berlaku utk issuer/reseller terkait
     */
    public static function fold(array $chain, int $now, array $cascadeRevokes = []): Entitlement
    {
        $issueEntry = null;
        foreach ($chain as $entry) {
            if (($entry['payload'] ?? null)?->payloadType === LicensePayload::TYPE_ISSUE) {
                $issueEntry = $entry;
                break;
            }
        }

        if ($issueEntry === null) {
            return Entitlement::absent();
        }

        /** @var array<string, array<int, array{event: IssuerEvent, payload: ?LicensePayload}>> $bySuccessorOf */
        $bySuccessorOf = [];
        foreach ($chain as $entry) {
            $replaces = self::replacesOf($entry);
            if ($replaces === null) {
                continue;
            }
            $bySuccessorOf[$replaces][] = $entry;
        }

        $cursor = $issueEntry;
        $terms = $issueEntry;
        $revokedEntry = null;
        $quarantined = false;

        while (true) {
            $successors = $bySuccessorOf[self::commitmentOf($cursor)] ?? [];

            if ($successors === []) {
                break;
            }

            if (count($successors) > 1) {
                $revoke = null;
                foreach ($successors as $candidate) {
                    if (self::isRevoke($candidate)) {
                        $revoke = $candidate;
                        break;
                    }
                }

                if ($revoke !== null) {
                    $revokedEntry = $revoke;
                    break;
                }

                $quarantined = true;
                break;
            }

            $cursor = $successors[0];

            if (self::isRevoke($cursor)) {
                $revokedEntry = $cursor;
                break;
            }

            // Posisi rantai maju melewati event tanpa payload supaya pencabutan
            // di belakangnya tetap terlihat, tapi syarat lisensi tidak ikut
            // maju — yang tak terbaca tak boleh memperpanjang apa pun.
            if ($cursor['payload'] !== null) {
                $terms = $cursor;
            }
        }

        $licenseId = $issueEntry['payload']->licenseId;
        $productId = $issueEntry['payload']->productId;

        if ($quarantined) {
            return Entitlement::quarantined($licenseId, $productId);
        }

        if ($revokedEntry !== null) {
            return Entitlement::revoked(
                $licenseId,
                $productId,
                $revokedEntry['payload']?->reasonCode ?? Entitlement::REASON_REVOKED_FEED_ONLY,
            );
        }

        foreach ($cascadeRevokes as $cascade) {
            if (! $cascade->appliesTo($cursor['event']->issueCounter)) {
                continue;
            }

            if ($cascade->productScope !== null && ! ProductScope::matches($cascade->productScope, $productId)) {
                continue;
            }

            return Entitlement::revoked($licenseId, $productId, 'cascade-revoke');
        }

        $payload = $terms['payload'];

        if ($payload->kind === LicensePayload::KIND_SUBSCRIPTION
            && $payload->effectiveExpiry !== null
            && $now > $payload->effectiveExpiry) {
            return Entitlement::expired($licenseId, $productId, $payload->nodePubkey, $payload->effectiveExpiry);
        }

        return Entitlement::active($licenseId, $productId, $payload->kind, $payload->nodePubkey, $payload->effectiveExpiry);
    }

    /** @param array{event: IssuerEvent, payload: ?LicensePayload} $entry */
    private static function commitmentOf(array $entry): string
    {
        return $entry['payload']?->commitment() ?? $entry['event']->licenseCommitment;
    }

    /** @param array{event: IssuerEvent, payload: ?LicensePayload} $entry */
    private static function replacesOf(array $entry): ?string
    {
        return $entry['payload']?->replacesCommitment ?? $entry['event']->replacesCommitment;
    }

    /** @param array{event: IssuerEvent, payload: ?LicensePayload} $entry */
    private static function isRevoke(array $entry): bool
    {
        return $entry['payload'] !== null
            ? $entry['payload']->payloadType === LicensePayload::TYPE_REVOKE
            : $entry['event']->action === IssuerEvent::ACTION_REVOKE;
    }
}
