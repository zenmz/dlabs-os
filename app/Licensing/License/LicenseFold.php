<?php

namespace App\Licensing\License;

use App\Licensing\Cert\ProductScope;
use App\Licensing\Governance\CascadeRevoke;

/** Effective entitlement fold over already-verified events; does not verify signatures, certs, or quota. A null payload yields revocations only, since missing renew/migrate payloads can only fail safe. */
final class LicenseFold
{
    /**
     * @param  array<int, array{event: IssuerEvent, payload: ?LicensePayload}>  $chain  all events+payloads for ONE license_id
     * @param  CascadeRevoke[]  $cascadeRevokes  governance cascade revokes applying to the related issuer/reseller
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

            // Advance the chain position past payload-less events so later revocations stay visible, but not their terms.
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
