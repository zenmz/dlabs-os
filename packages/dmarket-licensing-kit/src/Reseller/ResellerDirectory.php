<?php

namespace DLabs\DMarketLicensingKit\Reseller;

use App\Licensing\Cert\ResellerCert;
use App\Licensing\Governance\AuthorityEvent;
use App\Licensing\Governance\QuotaTopup;
use App\Licensing\Store\CertResolver;
use App\Licensing\Store\LicenseStore;
use App\Licensing\Store\Models\StoredAuthorityEvent;
use App\Licensing\Verifier\QuotaVerifier;

/**
 * Read-model reseller: cert + kuota efektif + pemakaian, dibaca dari
 * governance forest & license forest yang sudah tersimpan.
 *
 * Tinggal di kit (bukan di salah satu plugin) karena DUA plugin memakainya
 * dari sisi berlawanan: `DMarketResellerAdmin` melihat SEMUA reseller,
 * `DMarketReseller` melihat DIRINYA SENDIRI. Menaruhnya di salah satu plugin
 * berarti plugin lain mengimpor plugin — melanggar "tiap plugin paket
 * mandiri" — atau menyalin perhitungan kuota dua kali, yang justru bagian
 * paling tak boleh drift.
 *
 * Pemakaian kuota dibaca dari `issue_counter` tip IssuerEvent milik pubkey
 * reseller (bukan menghitung baris lisensi): itulah angka yang ditegakkan
 * `QuotaVerifier::isIssueCounterTransitionValid()`, jadi UI menampilkan
 * angka yang sama dengan yang menolak penerbitan saat kuota habis.
 */
final class ResellerDirectory
{
    public function __construct(
        private readonly CertResolver $certResolver,
        private readonly LicenseStore $store,
    ) {}

    /** @return array<int, array<string, mixed>> semua reseller yang pernah diterbitkan cert-nya, termasuk yang sudah revoked (ditandai). */
    public function all(): array
    {
        return StoredAuthorityEvent::query()
            ->where('action', AuthorityEvent::ACTION_CERT_ISSUE)
            ->where('status', StoredAuthorityEvent::STATUS_VALID)
            ->get()
            ->filter(fn (StoredAuthorityEvent $row) => ($row->payload['cert_type'] ?? null) === CertResolver::TYPE_RESELLER)
            ->map(fn (StoredAuthorityEvent $row) => $this->present($row->payload['cert']['cert_id'] ?? ''))
            ->filter()
            ->values()
            ->all();
    }

    /** @return array<string, mixed>|null null kalau cert_id bukan reseller / belum tiba di forest lokal. */
    public function find(string $certId): ?array
    {
        return $this->present($certId);
    }

    /** @return QuotaTopup[] semua top-up valid yang menyasar cert ini. */
    public function topupsFor(string $certId): array
    {
        return StoredAuthorityEvent::query()
            ->where('action', AuthorityEvent::ACTION_QUOTA_TOPUP)
            ->where('status', StoredAuthorityEvent::STATUS_VALID)
            ->get()
            ->filter(fn (StoredAuthorityEvent $row) => ($row->payload['reseller_cert_id'] ?? null) === $certId)
            ->map(fn (StoredAuthorityEvent $row) => QuotaTopup::fromArray($row->payload))
            ->values()
            ->all();
    }

    /** @return array<string, mixed>|null */
    private function present(string $certId): ?array
    {
        if ($certId === '') {
            return null;
        }

        $cert = $this->certResolver->resolve($certId);
        if (! $cert instanceof ResellerCert) {
            return null;
        }

        $topups = $this->topupsFor($certId);
        $effectiveQuota = QuotaVerifier::effectiveQuota($cert, $topups);
        $used = $this->store->tipFor($cert->resellerPubkey)?->issue_counter ?? 0;

        return [
            'cert_id' => $cert->certId,
            'reseller_pubkey' => $cert->resellerPubkey,
            'display_name_hash' => $cert->displayNameHash,
            'product_scope' => $cert->productScope,
            'allowed_kinds' => $cert->allowedKinds,
            'max_subscription_days' => $cert->maxSubscriptionDays,
            'not_before' => $cert->notBefore,
            'not_after' => $cert->notAfter,
            'root_epoch' => $cert->rootEpoch,
            'base_quota' => $cert->baseQuota,
            'effective_quota' => $effectiveQuota,
            'used' => (int) $used,
            'remaining' => max(0, $effectiveQuota - (int) $used),
            'revoked' => $this->certResolver->isRevoked($certId),
            'cascade_revocations' => $this->cascadeRevocationsFor($certId),
            'topups' => array_map(fn (QuotaTopup $t) => $t->toArray(), $topups),
        ];
    }

    /**
     * Cascade-revoke TERPISAH dari cert-revoke: cert bisa saja masih aktif
     * sementara sebagian lisensi terbitannya dicabut (mode
     * `from_issue_counter`). Menyatukan keduanya jadi satu flag "revoked"
     * akan menyembunyikan keadaan itu dari operator.
     *
     * @return array<int, array<string, mixed>>
     */
    private function cascadeRevocationsFor(string $certId): array
    {
        return StoredAuthorityEvent::query()
            ->where('action', AuthorityEvent::ACTION_CASCADE_REVOKE)
            ->where('status', StoredAuthorityEvent::STATUS_VALID)
            ->get()
            ->filter(fn (StoredAuthorityEvent $row) => ($row->payload['reseller_cert_id'] ?? null) === $certId)
            ->map(fn (StoredAuthorityEvent $row) => [
                'mode' => $row->payload['mode'] ?? null,
                'from_issue_counter' => $row->payload['from_issue_counter'] ?? null,
                'product_scope' => $row->payload['product_scope'] ?? null,
                'reason_code' => $row->payload['reason_code'] ?? null,
                'issued_at' => $row->payload['issued_at'] ?? null,
            ])
            ->values()
            ->all();
    }
}
