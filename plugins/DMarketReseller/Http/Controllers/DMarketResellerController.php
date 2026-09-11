<?php

namespace App\Plugins\DMarketReseller\Http\Controllers;

use App\Commerce\Order\OrderService;
use App\Http\Controllers\Controller;
use App\Licensing\Cert\SignerEndpointBinding;
use App\Licensing\DomainSeparation;
use App\Licensing\License\LicensePayload;
use App\Licensing\Store\CertResolver;
use App\Licensing\Store\Models\StoredIssuerEvent;
use App\Licensing\Store\Models\StoredProductDefinition;
use App\Licensing\Store\Models\StoredVendorOffer;
use App\Services\P2pService;
use DLabs\DMarketLicensingKit\Catalog\CatalogPublishService;
use DLabs\DMarketLicensingKit\Issuance\CertFieldSpec;
use DLabs\DMarketLicensingKit\Issuance\LicenseIssuanceService;
use DLabs\DMarketLicensingKit\Issuance\Models\LicenseBundleVaultRecord;
use DLabs\DMarketLicensingKit\Issuance\SigningRequestConflictException;
use DLabs\DMarketLicensingKit\Issuance\SigningRequestDraft;
use DLabs\DMarketLicensingKit\Issuance\SigningRequestQueue;
use DLabs\DMarketLicensingKit\KeyVault\EnvelopeDecryptionException;
use DLabs\DMarketLicensingKit\KeyVault\FailedAttemptTracker;
use DLabs\DMarketLicensingKit\KeyVault\HotKeyVault;
use DLabs\DMarketLicensingKit\KeyVault\KeyEnvelope;
use DLabs\DMarketLicensingKit\KeyVault\MachineId\MachineIdResolver;
use DLabs\DMarketLicensingKit\KeyVault\Support\CertVaultRole;
use DLabs\DMarketLicensingKit\KeyVault\Support\KeyVaultPaths;
use DLabs\DMarketLicensingKit\KeyVault\Support\LocalCertOwnership;
use DLabs\DMarketLicensingKit\KeyVault\UnlockedKey;
use DLabs\DMarketLicensingKit\Order\LicenseOrderService;
use DLabs\DMarketLicensingKit\Order\OrderSellerMismatchException;
use DLabs\DMarketLicensingKit\Order\OrderSellerResolver;
use DLabs\DMarketLicensingKit\Reseller\ResellerDirectory;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;
use Illuminate\Support\Facades\Http;
use Illuminate\Support\Str;
use RuntimeException;
use Throwable;

/**
 * HTTP glue portal RESELLER. Tidak ada satu pun aturan bisnis baru di sini:
 * order lewat `OrderService`, penerbitan/lifecycle lisensi lewat
 * `LicenseIssuanceService`, publikasi offer lewat `CatalogPublishService` —
 * service yang PERSIS SAMA dipakai jalur admin. Yang membedakan reseller dari
 * admin hanyalah cert & key yang dipakai menandatangani, bukan kode terpisah
 * dengan aturan sendiri (25-reseller-delegation.md).
 *
 * Vault key reseller: `reseller/{cert_id}` + `KeyEnvelope::ROLE_RESELLER` —
 * sengaja TIDAK berbagi slot dengan operational signer.
 */
class DMarketResellerController extends Controller
{
    public function __construct(
        private readonly ResellerDirectory $directory,
        private readonly OrderService $orders,
        private readonly LicenseOrderService $licenseOrders,
        private readonly LicenseIssuanceService $issuance,
        private readonly CatalogPublishService $catalog,
        private readonly P2pService $p2p,
    ) {}

    /**
     * Ringkasan cert + kuota. `available_certs` = cert reseller di forest yang
     * key-nya ADA di mesin ini — dipakai UI untuk memilih identitas tanpa
     * menebak; mesin lain memegang cert lain.
     */
    public function status(Request $request): JsonResponse
    {
        $data = $request->validate(['cert_id' => 'nullable|string|max:64']);

        $available = array_values(array_filter(
            $this->directory->all(),
            fn (array $r) => is_file(KeyVaultPaths::envelope($this->vaultRole($r['cert_id']))),
        ));

        $certId = $data['cert_id'] ?? ($available[0]['cert_id'] ?? null);

        return response()->json([
            'available_certs' => array_map(fn (array $r) => ['cert_id' => $r['cert_id'], 'revoked' => $r['revoked']], $available),
            'cert' => $certId !== null ? $this->directory->find($certId) : null,
            'products' => StoredProductDefinition::query()
                ->where('verify_status', StoredProductDefinition::VERIFY_VALID)
                ->orderBy('product_id')
                ->get(['product_id', 'display_name', 'available_kinds', 'allowed_terms_days'])
                ->unique('product_id')
                ->values(),
        ]);
    }

    /** Buat key reseller baru — pubkey-nya didaftarkan admin jadi ResellerCert lewat root ceremony. */
    public function generateKey(Request $request): JsonResponse
    {
        $data = $request->validate([
            'cert_id' => 'required|string|max:64',
            'passphrase' => 'required|string|min:14',
        ]);

        try {
            $envelope = $this->vaultFor($data['cert_id'])->generate($data['passphrase']);
        } catch (RuntimeException $e) {
            return response()->json(['message' => $e->getMessage()], 409);
        }

        return response()->json([
            'cert_id' => $data['cert_id'],
            'holder_pubkey' => $envelope->publicKeyHex,
            'message' => 'Key reseller dibuat. Ajukan cert-nya lewat tombol "Ajukan Cert" — pengajuan masuk antrean DMarket Ops untuk ditandatangani Root Council.',
        ], 201);
    }

    /**
     * Ajukan ResellerCert: siapkan key milik sendiri lalu masukkan ke antrean
     * signing-request. Satu langkah, tanpa menyalin pubkey ke panel lain.
     *
     * Antreannya milik plugin `DMarketOps`; di sini kita cuma kenal interface
     * `SigningRequestQueue` dari kit. Pemanggilan HTTP internal ke plugin itu
     * SENGAJA dihindari — akan menabrak CSRF/`Sec-Fetch-Site` dan kehilangan
     * transaksi.
     */
    public function requestCert(Request $request): JsonResponse
    {
        if (! app()->bound(SigningRequestQueue::class)) {
            return response()->json(['message' => 'Plugin DMarket Ops (antrean penerbitan cert) tidak terpasang di node ini — pengajuan cert tak bisa diproses.'], 503);
        }

        $data = $request->validate([
            ...CertFieldSpec::commonRules(),
            ...CertFieldSpec::rules(CertResolver::TYPE_RESELLER),
            'passphrase' => 'required|string|min:14',
            'holder_label' => 'nullable|string|max:255',
        ]);

        // Unlock-or-generate: envelope untuk cert_id ini sering SUDAH ada
        // (dibuat lewat dialog Unlock atau POST /keys), dan `generate()`
        // melempar kalau filenya ada. Passphrase tetap wajib benar — kalau
        // salah, pengajuan ditolak alih-alih mengantre pubkey yang tak bisa
        // dibuka pemiliknya sendiri.
        $vault = $this->vaultFor($data['cert_id']);
        if ($vault->exists()) {
            $key = $this->unlockKey($data['cert_id'], $data['passphrase']);
            if ($key === null) {
                return response()->json(['message' => 'Passphrase key reseller salah — key untuk cert_id ini sudah ada, tapi tak bisa dibuka.'], 422);
            }
            $holderPubkey = $key->publicKeyHex;
        } else {
            try {
                $holderPubkey = $vault->generate($data['passphrase'])->publicKeyHex;
            } catch (RuntimeException $e) {
                return response()->json(['message' => $e->getMessage()], 409);
            }
        }

        try {
            $enqueued = app(SigningRequestQueue::class)->enqueue(new SigningRequestDraft(
                certType: CertResolver::TYPE_RESELLER,
                certId: $data['cert_id'],
                holderPubkey: $holderPubkey,
                productScope: $data['product_scope'],
                notBefore: $data['not_before'],
                notAfter: $data['not_after'],
                certFields: CertFieldSpec::build(CertResolver::TYPE_RESELLER, $data),
                holderLabel: $data['holder_label'] ?? null,
            ));
        } catch (SigningRequestConflictException $e) {
            return response()->json(['message' => $e->getMessage()], 409);
        }

        return response()->json([
            ...$enqueued,
            'message' => 'Diajukan ke antrean DMarket Ops — menunggu tanda tangan Root Council.',
        ], 201);
    }

    // ---------------------------------------------------------------
    // Offer — tanpa ini kotak order tak akan pernah terisi: buyer hanya
    // bisa memesan dari VendorOffer terverifikasi di MarketStore.
    // ---------------------------------------------------------------

    public function offers(Request $request): JsonResponse
    {
        $data = $request->validate(['cert_id' => 'nullable|string|max:64']);

        $query = StoredVendorOffer::query()->latest('valid_from');
        if (! empty($data['cert_id'])) {
            $query->where('seller_cert_id', $data['cert_id']);
        }

        return response()->json(['offers' => $query->get()]);
    }

    public function storeOffer(Request $request): JsonResponse
    {
        $data = $request->validate([
            'offer_id' => 'nullable|string|max:128',
            'product_id' => 'required|string|max:128',
            'kind' => 'required|string|in:lifetime,subscription',
            'term_days' => 'nullable|integer|min:1',
            'currency' => 'required|string|max:8',
            'amount_minor' => 'required|integer|min:0',
            'note' => 'nullable|string|max:1000',
            'valid_days' => 'nullable|integer|min:1',
            'cert_id' => 'required|string|max:64',
            'passphrase' => 'required|string|min:14',
        ]);

        $key = $this->unlockKey($data['cert_id'], $data['passphrase']);
        if ($key === null) {
            return response()->json(['message' => 'Key reseller belum dibuat untuk cert ini, atau passphrase salah.'], 422);
        }

        $identity = $this->resolveLocalIdentity();
        if ($identity['endpoint_id'] === null || $identity['encryption_pubkey'] === null) {
            return response()->json(['message' => 'Identitas P2P device ini belum siap — offer butuh endpoint_id & encryption_pubkey supaya buyer bisa mengirim order ke sini.'], 409);
        }

        $now = time();
        $binding = $this->buildSignedBinding($data['cert_id'], $identity['endpoint_id'], $identity['encryption_pubkey'], $key, $now);

        try {
            $offer = $this->catalog->publishOffer(
                offerId: $data['offer_id'] ?: (string) Str::uuid(),
                sellerCertId: $data['cert_id'],
                productId: $data['product_id'],
                kind: $data['kind'],
                termDays: $data['kind'] === 'subscription' ? ($data['term_days'] ?? null) : null,
                currency: $data['currency'],
                amountMinor: $data['amount_minor'],
                validFrom: $now,
                validUntil: $now + ((int) ($data['valid_days'] ?? 365)) * 86400,
                note: $data['note'] ?? null,
                binding: $binding,
                sellerKey: $key,
                now: $now,
            );
        } catch (Throwable $e) {
            return response()->json(['message' => $e->getMessage()], 422);
        }

        return response()->json([...$offer->toArray(), 'offer_hash' => $offer->offerHash()], 201);
    }

    // ---------------------------------------------------------------
    // Order — sama persis DMarketOrderApproval, beda vault key saja.
    // ---------------------------------------------------------------

    /**
     * Inbox HANYA order untuk cert reseller yang key-nya ada di mesin ini —
     * pembedanya benar-benar tinggal satu konstanta direktori vault dari
     * `DMarketOrderApproval`, sesuai komentar di atas.
     */
    public function orders(): JsonResponse
    {
        $certIds = LocalCertOwnership::certIdsFor(CertVaultRole::dir(CertResolver::TYPE_RESELLER));

        return response()->json([
            'orders' => OrderSellerResolver::licenseInboxFor($certIds)->get(),
            'unknown_orders' => OrderSellerResolver::licenseInboxUnknown()->get(),
        ]);
    }

    public function acceptOrder(Request $request, string $orderId): JsonResponse
    {
        $data = $request->validate([
            'amount_minor' => 'required|integer|min:1',
            'currency' => 'required|string|max:8',
            'payment_instructions' => 'required|string|max:2000',
            'deadline_days' => 'nullable|integer|min:1',
            'cert_id' => 'required|string|max:64',
            'passphrase' => 'required|string|min:14',
        ]);

        $key = $this->unlockKey($data['cert_id'], $data['passphrase']);
        if ($key === null) {
            return response()->json(['message' => 'Key reseller belum siap atau passphrase salah.'], 422);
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

    /** Reject = transisi lokal tanpa signature baru (lihat OrderService::reject) — tak butuh passphrase. */
    public function rejectOrder(Request $request, string $orderId): JsonResponse
    {
        $data = $request->validate(['reason_code' => 'nullable|string|max:255']);

        try {
            $record = $this->orders->reject($orderId, $data['reason_code'] ?? 'rejected-by-reseller', time());
        } catch (Throwable $e) {
            return response()->json(['message' => $e->getMessage()], 422);
        }

        return response()->json($record);
    }

    /** Hangus = transisi lokal sesudah tenggat bayar lewat (lihat OrderService::expire) — tak butuh passphrase. */
    public function expireOrder(Request $request, string $orderId): JsonResponse
    {
        $data = $request->validate(['reason_code' => 'nullable|string|max:255']);

        try {
            $record = $this->orders->expire($orderId, $data['reason_code'] ?? 'payment-deadline-passed', time());
        } catch (Throwable $e) {
            return response()->json(['message' => $e->getMessage()], 422);
        }

        return response()->json($record);
    }

    public function approveOrder(Request $request, string $orderId): JsonResponse
    {
        $data = $request->validate([
            'cert_id' => 'required|string|max:64',
            'passphrase' => 'required|string|min:14',
        ]);

        $key = $this->unlockKey($data['cert_id'], $data['passphrase']);
        if ($key === null) {
            return response()->json(['message' => 'Key reseller belum siap atau passphrase salah.'], 422);
        }

        try {
            $record = $this->licenseOrders->approve($orderId, $data['cert_id'], $key, time());
        } catch (OrderSellerMismatchException $e) {
            // 403, bukan 422: bentuk request & state order sah — yang salah
            // identitas penerbitnya.
            return response()->json(['message' => $e->getMessage()], 403);
        } catch (Throwable $e) {
            // Kuota habis muncul di sini sebagai penolakan pipeline ingest
            // (QuotaVerifier), bukan sebagai cek terpisah di controller —
            // satu sumber kebenaran.
            return response()->json(['message' => $e->getMessage()], 422);
        }

        return response()->json($record);
    }

    // ---------------------------------------------------------------
    // Lisensi terbitan reseller ini
    // ---------------------------------------------------------------

    public function licenses(Request $request): JsonResponse
    {
        $data = $request->validate(['cert_id' => 'required|string|max:64']);

        $cert = $this->directory->find($data['cert_id']);
        if ($cert === null) {
            return response()->json(['message' => "Reseller cert \"{$data['cert_id']}\" tak dikenal di forest lokal."], 404);
        }

        return response()->json(['licenses' => $this->licensesFor($cert['reseller_pubkey'])]);
    }

    public function renewLicense(Request $request, string $licenseId): JsonResponse
    {
        return $this->licenseAction($request, $licenseId, ['additional_term_days' => 'required|integer|min:1'],
            fn (LicensePayload $payload, UnlockedKey $key, array $data) => $this->issuance->renew(
                currentPayload: $payload,
                additionalTermSeconds: (int) $data['additional_term_days'] * 86400,
                key: $key,
                now: time(),
            ));
    }

    public function revokeLicense(Request $request, string $licenseId): JsonResponse
    {
        return $this->licenseAction($request, $licenseId, ['reason_code' => 'required|string|max:255'],
            fn (LicensePayload $payload, UnlockedKey $key, array $data) => $this->issuance->revoke(
                currentPayload: $payload,
                reasonCode: $data['reason_code'],
                key: $key,
                now: time(),
            ));
    }

    public function migrateLicense(Request $request, string $licenseId): JsonResponse
    {
        return $this->licenseAction($request, $licenseId, [
            'new_node_pubkey' => 'required|string|max:128',
            'reason_code' => 'required|string|max:255',
        ], fn (LicensePayload $payload, UnlockedKey $key, array $data) => $this->issuance->migrate(
            currentPayload: $payload,
            newNodePubkey: $data['new_node_pubkey'],
            reasonCode: $data['reason_code'],
            requesterCertId: $data['cert_id'],
            key: $key,
            now: time(),
        ));
    }

    /**
     * Kerangka bersama renew/revoke/migrate: validasi → unlock key → ambil
     * payload TERKINI dari vault penerbit → jalankan aksi.
     *
     * Payload privat datang dari `LicenseIssuanceService::currentPayloadFor()`
     * (vault penerbit) — bukan dari request. Membiarkan klien mengirim payload
     * berarti membiarkannya memilih commitment mana yang di-replace.
     */
    private function licenseAction(Request $request, string $licenseId, array $rules, callable $run): JsonResponse
    {
        $data = $request->validate([
            ...$rules,
            'cert_id' => 'required|string|max:64',
            'passphrase' => 'required|string|min:14',
        ]);

        $key = $this->unlockKey($data['cert_id'], $data['passphrase']);
        if ($key === null) {
            return response()->json(['message' => 'Key reseller belum siap atau passphrase salah.'], 422);
        }

        $payload = $this->issuance->currentPayloadFor($licenseId);
        if ($payload === null) {
            return response()->json(['message' => "Node ini tak memegang LicensePayload untuk {$licenseId} — hanya penerbitnya yang bisa mengubah lisensi ini."], 404);
        }

        try {
            $result = $run($payload, $key, $data);
        } catch (Throwable $e) {
            // Pesan MigrationGuard (cooldown 24 jam, batas 3x/90 hari, bukan
            // penerbit asli) diteruskan apa adanya — itu informasi yang
            // memang perlu dibaca operator, bukan detail internal.
            return response()->json(['message' => $e->getMessage()], 422);
        }

        return response()->json([
            'event_hash' => $result['event']->eventHash(),
            'license' => $this->presentPayload($result['payload']),
        ], 201);
    }

    /**
     * Lisensi yang diterbitkan pubkey ini, satu baris per `license_id` (tip
     * rantai). Status dibaca dari `payload_type` tip: revoke = dicabut.
     *
     * @return array<int, array<string, mixed>>
     */
    private function licensesFor(string $issuerPubkey): array
    {
        $commitments = StoredIssuerEvent::query()
            ->where('issuer_pubkey', $issuerPubkey)
            ->where('status', StoredIssuerEvent::STATUS_VALID)
            ->pluck('license_commitment')
            ->all();

        $licenseIds = LicenseBundleVaultRecord::query()
            ->whereIn('license_commitment', $commitments)
            ->pluck('license_id')
            ->unique()
            ->values();

        return $licenseIds
            ->map(fn (string $licenseId) => $this->presentPayload($this->issuance->currentPayloadFor($licenseId)))
            ->filter()
            ->values()
            ->all();
    }

    /** @return array<string, mixed>|null */
    private function presentPayload(?LicensePayload $payload): ?array
    {
        if ($payload === null) {
            return null;
        }

        return [
            'license_id' => $payload->licenseId,
            'product_id' => $payload->productId,
            'kind' => $payload->kind,
            'node_pubkey' => $payload->nodePubkey,
            'issued_at' => $payload->issuedAt,
            'effective_expiry' => $payload->effectiveExpiry,
            'payload_type' => $payload->payloadType,
            'revoked' => $payload->payloadType === LicensePayload::TYPE_REVOKE,
            'reason_code' => $payload->reasonCode,
        ];
    }

    // ---------------------------------------------------------------
    // Key & identitas
    // ---------------------------------------------------------------

    private function vaultRole(string $certId): string
    {
        return "reseller/{$certId}";
    }

    private function vaultFor(string $certId): HotKeyVault
    {
        $role = $this->vaultRole($certId);

        return new HotKeyVault(
            KeyEnvelope::ROLE_RESELLER,
            DomainSeparation::NETWORK_ID,
            KeyVaultPaths::envelope($role),
            MachineIdResolver::detect(),
            new FailedAttemptTracker(KeyVaultPaths::attempts($role)),
        );
    }

    private function unlockKey(string $certId, string $passphrase): ?UnlockedKey
    {
        $vault = $this->vaultFor($certId);
        if (! $vault->exists()) {
            return null;
        }

        try {
            return $vault->unlock($passphrase, time());
        } catch (EnvelopeDecryptionException) {
            return null;
        }
    }

    /** Satu signature signer-key (opsi (a)) — pola `DMarketCatalogController`. */
    private function buildSignedBinding(string $certId, string $endpointId, string $encryptionPubkey, UnlockedKey $key, int $now): SignerEndpointBinding
    {
        $bindingId = (string) Str::uuid();

        $unsigned = new SignerEndpointBinding(
            networkId: DomainSeparation::NETWORK_ID,
            bindingId: $bindingId,
            signerCertId: $certId,
            signerPubkey: $key->publicKeyHex,
            endpointId: $endpointId,
            encryptionPubkey: $encryptionPubkey,
            bindingSequence: 1,
            notBefore: $now,
            notAfter: $now + 365 * 86400,
            signatureBySignerKey: '',
        );

        return new SignerEndpointBinding(
            networkId: DomainSeparation::NETWORK_ID,
            bindingId: $bindingId,
            signerCertId: $certId,
            signerPubkey: $key->publicKeyHex,
            endpointId: $endpointId,
            encryptionPubkey: $encryptionPubkey,
            bindingSequence: 1,
            notBefore: $now,
            notAfter: $now + 365 * 86400,
            signatureBySignerKey: $key->sign($unsigned->signingBytes()),
        );
    }

    /** @return array{endpoint_id: ?string, encryption_pubkey: ?string} */
    private function resolveLocalIdentity(): array
    {
        try {
            $endpointId = (string) (Http::acceptJson()->get($this->p2p->daemonBase().'/identity')->throw()->json('endpoint_id') ?? '');
        } catch (Throwable) {
            return ['endpoint_id' => null, 'encryption_pubkey' => null];
        }

        if ($endpointId === '') {
            return ['endpoint_id' => null, 'encryption_pubkey' => null];
        }

        $self = collect($this->p2p->listContacts())->firstWhere('endpoint_id', $endpointId);

        return ['endpoint_id' => $endpointId, 'encryption_pubkey' => $self['enc_pubkey'] ?? null];
    }
}
