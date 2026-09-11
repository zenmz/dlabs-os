<?php

namespace App\Plugins\DMarketResellerAdmin\Http\Controllers;

use App\Http\Controllers\Controller;
use App\Licensing\DomainSeparation;
use App\Licensing\Governance\CascadeRevoke;
use App\Licensing\Governance\QuotaTopup;
use App\Licensing\Store\CertResolver;
use DLabs\DMarketLicensingKit\Issuance\GovernanceIssuanceService;
use DLabs\DMarketLicensingKit\KeyVault\EnvelopeDecryptionException;
use DLabs\DMarketLicensingKit\KeyVault\FailedAttemptTracker;
use DLabs\DMarketLicensingKit\KeyVault\HotKeyVault;
use DLabs\DMarketLicensingKit\KeyVault\MachineId\MachineIdResolver;
use DLabs\DMarketLicensingKit\KeyVault\Support\CertVaultRole;
use DLabs\DMarketLicensingKit\KeyVault\Support\KeyVaultPaths;
use DLabs\DMarketLicensingKit\KeyVault\UnlockedKey;
use DLabs\DMarketLicensingKit\Reseller\ResellerDirectory;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;
use InvalidArgumentException;
use Throwable;

/**
 * HTTP glue panel "Kelola Reseller" sisi ADMIN → `GovernanceIssuanceService`
 * (25-reseller-delegation.md) — jalur yang sama persis dengan CLI
 * `reseller:topup`/`reseller:cascade-revoke` di plugin ini, bukan jalur kedua.
 *
 * Penerbitan ResellerCert BARU sengaja TIDAK ada di sini: itu keputusan Root
 * Council lewat root ceremony (`DMarketGovernance`). Panel ini hanya mengelola
 * reseller yang cert-nya SUDAH ada.
 *
 * `request_id` (idempotency key) dikirim UI, bukan diturunkan di sini.
 * `GovernanceIssuanceService` men-default-kannya ke hash argumen TANPA unsur
 * waktu, jadi tanpa parameter ini top-up kedua yang argumennya sama persis
 * (jumlah + alasan) hanya mengembalikan event lama sambil melaporkan sukses —
 * kuota tak bertambah, dan tak ada cara memaksa event baru dari UI. Dengan
 * kunci dari UI: retry percobaan yang sama tetap aman, top-up berikutnya yang
 * memang disengaja tetap bisa terbit.
 */
class DMarketResellerAdminController extends Controller
{
    private const array ALLOWED_REASONS = [
        QuotaTopup::REASON_PREPAID_CREDIT,
        QuotaTopup::REASON_CORRECTION,
        QuotaTopup::REASON_PROMOTION,
    ];

    public function __construct(
        private readonly GovernanceIssuanceService $governance,
        private readonly ResellerDirectory $directory,
    ) {}

    public function index(): JsonResponse
    {
        return response()->json([
            'resellers' => $this->directory->all(),
            'reasons' => self::ALLOWED_REASONS,
        ]);
    }

    public function topup(Request $request, string $certId): JsonResponse
    {
        $data = $request->validate([
            'additional_quota' => 'required|integer|min:1',
            'reason_code' => 'required|string|in:'.implode(',', self::ALLOWED_REASONS),
            'cert_id' => 'required|string|max:64',
            'passphrase' => 'required|string|min:14',
            'request_id' => 'nullable|string|max:64',
        ]);

        if ($this->directory->find($certId) === null) {
            return response()->json(['message' => "Reseller cert \"{$certId}\" tak dikenal di forest governance lokal."], 404);
        }

        $key = $this->unlockAdminKey($data['cert_id'], $data['passphrase']);
        if ($key === null) {
            return response()->json(['message' => 'Key operational signer belum siap atau passphrase salah.'], 422);
        }

        try {
            $event = $this->governance->topup(
                resellerCertId: $certId,
                additionalQuota: $data['additional_quota'],
                reasonCode: $data['reason_code'],
                adminKey: $key,
                adminCertId: $data['cert_id'],
                now: time(),
                requestId: $data['request_id'] ?? null,
            );
        } catch (Throwable $e) {
            return response()->json(['message' => $e->getMessage()], 422);
        }

        return response()->json([
            'event_id' => $event->eventId,
            'event_hash' => $event->eventHash(),
            'reseller' => $this->directory->find($certId),
        ], 201);
    }

    public function cascadeRevoke(Request $request, string $certId): JsonResponse
    {
        $data = $request->validate([
            'mode' => 'required|string|in:'.CascadeRevoke::MODE_NONE.','.CascadeRevoke::MODE_FROM_ISSUE_COUNTER.','.CascadeRevoke::MODE_ALL,
            'from_issue_counter' => 'required_if:mode,'.CascadeRevoke::MODE_FROM_ISSUE_COUNTER.'|nullable|integer|min:0',
            'product_scope' => 'nullable|array',
            'product_scope.*' => 'string|max:128',
            'reason_code' => 'required|string|max:255',
            'cert_id' => 'required|string|max:64',
            'passphrase' => 'required|string|min:14',
            'request_id' => 'nullable|string|max:64',
        ]);

        if ($this->directory->find($certId) === null) {
            return response()->json(['message' => "Reseller cert \"{$certId}\" tak dikenal di forest governance lokal."], 404);
        }

        $key = $this->unlockAdminKey($data['cert_id'], $data['passphrase']);
        if ($key === null) {
            return response()->json(['message' => 'Key operational signer belum siap atau passphrase salah.'], 422);
        }

        try {
            $event = $this->governance->cascadeRevoke(
                resellerCertId: $certId,
                mode: $data['mode'],
                fromIssueCounter: $data['from_issue_counter'] ?? null,
                productScope: $data['product_scope'] ?? null,
                reasonCode: $data['reason_code'],
                adminKey: $key,
                adminCertId: $data['cert_id'],
                now: time(),
                requestId: $data['request_id'] ?? null,
            );
        } catch (InvalidArgumentException $e) {
            // mode=all ditolak service — wajib root ceremony. Diteruskan apa
            // adanya (409, bukan 422) supaya UI bisa mengarahkan operator ke
            // plugin DMarketGovernance alih-alih menyuruh "coba lagi".
            return response()->json(['message' => $e->getMessage()], 409);
        } catch (Throwable $e) {
            return response()->json(['message' => $e->getMessage()], 422);
        }

        return response()->json([
            'event_id' => $event->eventId,
            'event_hash' => $event->eventHash(),
            'reseller' => $this->directory->find($certId),
        ], 201);
    }

    /**
     * Envelope operational signer per cert_id (`operational-signer/{cert_id}`) —
     * path & role diturunkan `CertVaultRole`, satu sumber bersama
     * `DMarketOpsController`/`DMarketCatalogController`/
     * `DMarketOrderApprovalController` dan CLI (`UnlocksKey`).
     */
    private function unlockAdminKey(string $certId, string $passphrase): ?UnlockedKey
    {
        $role = CertVaultRole::path(CertResolver::TYPE_OPERATIONAL_SIGNER, $certId);
        $vault = new HotKeyVault(
            CertVaultRole::envelopeRole(CertResolver::TYPE_OPERATIONAL_SIGNER),
            DomainSeparation::NETWORK_ID,
            KeyVaultPaths::envelope($role),
            MachineIdResolver::detect(),
            new FailedAttemptTracker(KeyVaultPaths::attempts($role)),
        );
        if (! $vault->exists()) {
            return null;
        }

        try {
            return $vault->unlock($passphrase, time());
        } catch (EnvelopeDecryptionException) {
            return null;
        }
    }
}
