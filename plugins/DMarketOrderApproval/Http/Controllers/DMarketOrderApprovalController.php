<?php

namespace App\Plugins\DMarketOrderApproval\Http\Controllers;

use App\Commerce\Order\OrderService;
use App\Http\Controllers\Controller;
use App\Licensing\DomainSeparation;
use App\Licensing\Store\CertResolver;
use DLabs\DMarketLicensingKit\KeyVault\EnvelopeDecryptionException;
use DLabs\DMarketLicensingKit\KeyVault\FailedAttemptTracker;
use DLabs\DMarketLicensingKit\KeyVault\HotKeyVault;
use DLabs\DMarketLicensingKit\KeyVault\MachineId\MachineIdResolver;
use DLabs\DMarketLicensingKit\KeyVault\Support\CertVaultRole;
use DLabs\DMarketLicensingKit\KeyVault\Support\KeyVaultPaths;
use DLabs\DMarketLicensingKit\KeyVault\Support\LocalCertOwnership;
use DLabs\DMarketLicensingKit\KeyVault\UnlockedKey;
use DLabs\DMarketLicensingKit\Order\LicenseOrderService;
use DLabs\DMarketLicensingKit\Order\OrderSellerMismatchException;
use DLabs\DMarketLicensingKit\Order\OrderSellerResolver;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;
use Throwable;

/**
 * HTTP glue sisi seller (approval) → `OrderService::accept/reject/approve`
 * (35-order-protocol.md). Reuse logika `order:accept`/`order:reject`/
 * `order:approve` CLI — unlock key operational signer via passphrase
 * (`HotKeyVault`, pola persis `DMarketOpsController`).
 */
class DMarketOrderApprovalController extends Controller
{
    public function __construct(
        private readonly OrderService $orders,
        private readonly LicenseOrderService $licenseOrders,
    ) {}

    /**
     * Inbox HANYA order untuk cert operational signer yang key-nya ada di mesin
     * ini. Sebelumnya `where('role','seller')` polos — sehingga order milik
     * reseller muncul di panel admin dan order vertikal barang ikut bocor ke
     * inbox lisensi. `00-overview.md` sendiri menjanjikan "UI memisahkan
     * workspace per mode supaya aksi privileged tidak tercampur".
     *
     * `unknown_orders` bukan pelengkap kosmetik: order yang penjualnya tak bisa
     * ditentukan (offer tak ada di katalog lokal) harus tetap terlihat, bukan
     * lenyap diam-diam — bug yang ditutup di sini justru bug visibilitas.
     */
    public function index(): JsonResponse
    {
        $certIds = LocalCertOwnership::certIdsFor(CertVaultRole::dir(CertResolver::TYPE_OPERATIONAL_SIGNER));

        return response()->json([
            'orders' => OrderSellerResolver::licenseInboxFor($certIds)->get(),
            'unknown_orders' => OrderSellerResolver::licenseInboxUnknown()->get(),
        ]);
    }

    public function accept(Request $request, string $orderId): JsonResponse
    {
        $data = $request->validate([
            'amount_minor' => 'required|integer|min:1',
            'currency' => 'required|string|max:8',
            'payment_instructions' => 'required|string|max:2000',
            'deadline_days' => 'nullable|integer|min:1',
            'cert_id' => 'required|string|max:64',
            'passphrase' => 'required|string|min:14',
        ]);

        $key = $this->unlockSignerKey($data['cert_id'], $data['passphrase']);
        if ($key === null) {
            return response()->json(['message' => 'Key operational signer belum siap atau passphrase salah.'], 422);
        }

        $now = time();

        try {
            $record = $this->orders->accept(
                orderId: $orderId,
                amountMinor: $data['amount_minor'],
                currency: $data['currency'],
                paymentDeadline: $now + ((int) ($data['deadline_days'] ?? 3)) * 86400,
                paymentInstructions: $data['payment_instructions'],
                sellerKey: $key,
                now: $now,
            );
        } catch (Throwable $e) {
            return response()->json(['message' => $e->getMessage()], 422);
        }

        return response()->json($record);
    }

    /** Reject = transisi lokal, tanpa signature baru (lihat OrderService::reject) — tak butuh passphrase. */
    public function reject(Request $request, string $orderId): JsonResponse
    {
        $data = $request->validate(['reason_code' => 'nullable|string|max:255']);

        try {
            $record = $this->orders->reject($orderId, $data['reason_code'] ?? 'rejected-by-seller', time());
        } catch (Throwable $e) {
            return response()->json(['message' => $e->getMessage()], 422);
        }

        return response()->json($record);
    }

    /**
     * Hangus = transisi lokal sesudah tenggat bayar lewat, tanpa signature baru
     * (lihat OrderService::expire) — tak butuh passphrase. Satu-satunya jalan
     * keluar penjual dari order `accepted` yang buyer-nya tak pernah membayar.
     */
    public function expire(Request $request, string $orderId): JsonResponse
    {
        $data = $request->validate(['reason_code' => 'nullable|string|max:255']);

        try {
            $record = $this->orders->expire($orderId, $data['reason_code'] ?? 'payment-deadline-passed', time());
        } catch (Throwable $e) {
            return response()->json(['message' => $e->getMessage()], 422);
        }

        return response()->json($record);
    }

    public function approve(Request $request, string $orderId): JsonResponse
    {
        $data = $request->validate([
            'cert_id' => 'required|string|max:64',
            'passphrase' => 'required|string|min:14',
        ]);

        $key = $this->unlockSignerKey($data['cert_id'], $data['passphrase']);
        if ($key === null) {
            return response()->json(['message' => 'Key operational signer belum siap atau passphrase salah.'], 422);
        }

        try {
            $record = $this->licenseOrders->approve($orderId, $data['cert_id'], $key, time());
        } catch (OrderSellerMismatchException $e) {
            // 403, bukan 422: bentuk request & state order sah — yang salah
            // identitas penerbitnya. 422 akan terbaca operator sebagai "isian
            // salah" dan menyembunyikan sifat sebenarnya.
            return response()->json(['message' => $e->getMessage()], 403);
        } catch (Throwable $e) {
            return response()->json(['message' => $e->getMessage()], 422);
        }

        return response()->json($record);
    }

    /**
     * Envelope operational signer disimpan PER cert_id (`operational-signer/{cert_id}`),
     * BUKAN slot global tunggal — key digenerate lewat alur "ajukan" UI, satu
     * envelope per cert_id, mendukung antrean multi-cert. `cert_id` seller SELALU
     * dipilih eksplisit di request accept/approve, jadi key-nya di-unlock dari
     * path itu juga.
     *
     * Path & role envelope diturunkan `CertVaultRole`, satu sumber bersama
     * `DMarketOpsController`/`DMarketCatalogController` dan CLI (`UnlocksKey`).
     */
    private function unlockSignerKey(string $certId, string $passphrase): ?UnlockedKey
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
