<?php

namespace App\Licensing\Store;

use App\Events\AuthorityEventStored;
use App\Events\CertRevoked;
use App\Licensing\Capability;
use App\Licensing\Cert\OperationalSignerCert;
use App\Licensing\DomainSeparation;
use App\Licensing\Governance\AuthorityEvent;
use App\Licensing\Store\Models\StoredAuthorityEvent;
use App\Licensing\Verifier\ChainVerifier;

/**
 * Ingest governance forest (AuthorityEvent) — paralel LicenseIngestPipeline.
 * Urutan sama dgn 8-langkah verifikasi IssuerEvent, disesuaikan konteks
 * root-authored vs signer-authored (10-trust-chain.md,
 * 22-license-replication-and-verification.md).
 */
final class AuthorityIngestPipeline
{
    private const array CAPABILITY_BY_ACTION = [
        AuthorityEvent::ACTION_CERT_ISSUE => Capability::ResellerIssue,
        AuthorityEvent::ACTION_CERT_REVOKE => Capability::ResellerRevoke,
        AuthorityEvent::ACTION_QUOTA_TOPUP => Capability::ResellerTopup,
        AuthorityEvent::ACTION_QUOTA_ADJUSTMENT => Capability::ResellerTopup,
        AuthorityEvent::ACTION_CASCADE_REVOKE => Capability::ResellerRevokeCascade,
    ];

    public function __construct(
        private readonly RootPolicyResolver $rootPolicies,
        private readonly CertResolver $certResolver,
    ) {}

    public function ingest(AuthorityEvent $event): IngestResult
    {
        if ($event->networkId !== DomainSeparation::NETWORK_ID) {
            return IngestResult::invalid('network_id tidak dikenal');
        }
        if ($event->schemaVersion !== DomainSeparation::SCHEMA_VERSION) {
            return IngestResult::invalid('schema_version tidak dikenal');
        }

        $eventHash = $event->eventHash();

        if (StoredAuthorityEvent::query()->whereKey($eventHash)->exists()) {
            return IngestResult::duplicate($eventHash);
        }

        if ($event->isRootAuthored()) {
            $signatureCheck = $this->verifyRootAuthored($event);
            if ($signatureCheck !== null) {
                return $signatureCheck;
            }
        } else {
            $signatureCheck = $this->verifySignerAuthored($event);
            if ($signatureCheck instanceof IngestResult) {
                return $signatureCheck;
            }
        }

        // Kontinuitas chain per-authority_id.
        if ($event->isGenesis()) {
            // G2 #8: genesis root:epoch{N>1} wajib sudah ada root-rotate valid yang membuka epoch itu.
            if ($event->isRootAuthored() && $this->rootEpochOf($event->authorityId) > 1) {
                $opened = StoredAuthorityEvent::query()
                    ->where('action', AuthorityEvent::ACTION_ROOT_ROTATE)
                    ->where('status', StoredAuthorityEvent::STATUS_VALID)
                    ->get()
                    ->contains(fn (StoredAuthorityEvent $r) => ($r->payload['new_policy']['epoch'] ?? null) === $this->rootEpochOf($event->authorityId));

                if (! $opened) {
                    return IngestResult::invalid("root:epoch{$this->rootEpochOf($event->authorityId)} belum dibuka root-rotate — dua epoch aktif tanpa penghubung ditolak.");
                }
            }
        } else {
            $prevRow = StoredAuthorityEvent::query()
                ->where('authority_id', $event->authorityId)
                ->where('authority_sequence', $event->authoritySequence - 1)
                ->where('status', StoredAuthorityEvent::STATUS_VALID)
                ->first();

            if ($prevRow === null) {
                return $this->quarantine($event, ['parent:'.$event->authorityId.':'.($event->authoritySequence - 1)]);
            }

            if (! ChainVerifier::verifyAuthorityChainContinuity($event, $prevRow->toAuthorityEvent())) {
                return IngestResult::invalid('kontinuitas chain authority tidak valid (sequence/prev_hash/hash mismatch).');
            }
        }

        StoredAuthorityEvent::fromAuthorityEvent($event, StoredAuthorityEvent::STATUS_VALID)->save();

        // Revocation harus MENUTUP yang sudah terlanjur terbuka, bukan cuma
        // menolak yang datang sesudahnya. Dipancarkan di sini — bukan di
        // listener feed — karena ini satu-satunya titik yang dilewati SEMUA
        // jalur masuk cert-revoke: feed lisensi, catch-up, ceremony/CLI lokal,
        // dan promosi baris yang tadinya quarantined (LicenseStore::
        // reprocessQuarantine() memanggil ingest() ini lagi).
        if ($event->action === AuthorityEvent::ACTION_CERT_REVOKE) {
            $certId = $event->payload['cert_id'] ?? null;
            if (is_string($certId)) {
                CertRevoked::dispatch($certId);
            }
        }

        // Kebalikannya: cert yang BARU TIBA bisa membuka gembok artefak yang
        // menunggunya di lapisan lain. Dipancarkan di titik yang sama, dengan
        // alasan yang sama.
        AuthorityEventStored::dispatch($eventHash, $event->action);

        return IngestResult::valid($eventHash);
    }

    private function verifyRootAuthored(AuthorityEvent $event): ?IngestResult
    {
        $policy = $this->rootPolicies->forEpoch($event->rootEpoch);
        if ($policy === null) {
            return IngestResult::invalid("RootPolicy epoch {$event->rootEpoch} tidak dikenal.");
        }

        if (! ChainVerifier::verifyAuthorityEventSignature($event, $policy, null)) {
            return IngestResult::invalid('Signature threshold root tidak valid utk AuthorityEvent ini.');
        }

        return null;
    }

    /** @return IngestResult|null null berarti lolos, lanjut ke langkah berikutnya */
    private function verifySignerAuthored(AuthorityEvent $event): ?IngestResult
    {
        $cert = $this->certResolver->resolve($event->authorityId);
        if ($cert === null) {
            return $this->quarantine($event, ['cert:'.$event->authorityId]);
        }

        if (! $cert instanceof OperationalSignerCert) {
            return IngestResult::invalid('Governance event signer-authored hanya sah dari OperationalSignerCert.');
        }

        if (! ChainVerifier::verifyAuthorityEventSignature($event, null, $cert->holderPubkey)) {
            return IngestResult::invalid('Signature signer tidak valid utk AuthorityEvent ini.');
        }

        $requiredCapability = self::CAPABILITY_BY_ACTION[$event->action] ?? null;
        if ($requiredCapability !== null && ! $cert->hasCapability($requiredCapability)) {
            return IngestResult::invalid("Cert {$event->authorityId} tidak punya capability {$requiredCapability->value}.");
        }

        return null;
    }

    private function rootEpochOf(string $authorityId): int
    {
        return (int) str_replace('root:epoch', '', $authorityId);
    }

    private function quarantine(AuthorityEvent $event, array $missingRefs): IngestResult
    {
        StoredAuthorityEvent::fromAuthorityEvent($event, StoredAuthorityEvent::STATUS_QUARANTINED, $missingRefs)->save();

        return IngestResult::quarantined($event->eventHash(), implode(',', $missingRefs));
    }
}
