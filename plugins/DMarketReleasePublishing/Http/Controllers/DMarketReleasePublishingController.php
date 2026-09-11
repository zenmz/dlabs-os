<?php

namespace App\Plugins\DMarketReleasePublishing\Http\Controllers;

use App\Http\Controllers\Controller;
use App\Licensing\DomainSeparation;
use App\Licensing\Package\PackageRelease;
use App\Licensing\Package\PackageStore;
use App\Licensing\Store\CertResolver;
use App\Licensing\Store\Models\StoredPackageRelease;
use App\Licensing\Store\Models\StoredPackageWithdrawal;
use App\Licensing\Store\Models\StoredProductDefinition;
use DLabs\DMarketLicensingKit\Issuance\CertFieldSpec;
use DLabs\DMarketLicensingKit\Issuance\SigningRequestConflictException;
use DLabs\DMarketLicensingKit\Issuance\SigningRequestDraft;
use DLabs\DMarketLicensingKit\Issuance\SigningRequestQueue;
use DLabs\DMarketLicensingKit\KeyVault\EnvelopeDecryptionException;
use DLabs\DMarketLicensingKit\KeyVault\FailedAttemptTracker;
use DLabs\DMarketLicensingKit\KeyVault\HotKeyVault;
use DLabs\DMarketLicensingKit\KeyVault\KeyEnvelope;
use DLabs\DMarketLicensingKit\KeyVault\MachineId\MachineIdResolver;
use DLabs\DMarketLicensingKit\KeyVault\Support\KeyVaultPaths;
use DLabs\DMarketLicensingKit\KeyVault\UnlockedKey;
use DLabs\DMarketLicensingKit\Package\ReleasePublishService;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;
use Illuminate\Support\Str;
use RuntimeException;
use Throwable;

/**
 * HTTP glue Panel Publikasi Release → `ReleasePublishService`
 * (40-package-delivery.md). Pola unlock signer meniru
 * `DMarketCatalogController`, TAPI dengan role vault `release-signer/{cert_id}`
 * — key release SENGAJA tak pernah sama dengan operational signer, itu inti
 * pemisahan "release ≠ pengeluaran lisensi".
 *
 * Byte artifact di-upload lewat multipart lalu disimpan content-addressed;
 * nama file dari client tidak pernah dipakai sebagai nama penyimpanan
 * (lihat `ArtifactStore`).
 */
class DMarketReleasePublishingController extends Controller
{
    public function __construct(
        private readonly ReleasePublishService $publisher,
        private readonly PackageStore $packages,
    ) {}

    public function status(): JsonResponse
    {
        return response()->json([
            ...$this->packages->statusSummary(),
            'products' => StoredProductDefinition::query()
                ->where('verify_status', StoredProductDefinition::VERIFY_VALID)
                ->orderBy('product_id')
                ->get(['product_id', 'display_name'])
                ->unique('product_id')
                ->values(),
        ]);
    }

    public function index(): JsonResponse
    {
        $withdrawn = $this->packages->withdrawnReleaseIds();

        return response()->json([
            'releases' => StoredPackageRelease::query()
                ->latest('issued_at')
                ->get()
                ->map(fn (StoredPackageRelease $row) => [
                    ...$row->toPackageRelease()->toArray(),
                    'content_hash' => $row->content_hash,
                    'verify_status' => $row->verify_status,
                    'missing_refs' => $row->missing_refs,
                    'withdrawn' => in_array($row->release_id, $withdrawn, true),
                ]),
            'withdrawals' => StoredPackageWithdrawal::query()->latest('issued_at')->get(),
        ]);
    }

    /** Buat key release signer baru (envelope ber-passphrase) — pubkey-nya dipakai saat mendaftarkan cert. */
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
            'message' => 'Key release signer dibuat. Ajukan cert-nya lewat tombol "Ajukan Cert" — pengajuan masuk antrean DMarket Ops untuk ditandatangani Root Council.',
        ], 201);
    }

    /**
     * Ajukan ReleaseSignerCert: siapkan key milik sendiri lalu masukkan ke
     * antrean signing-request. Satu langkah, tanpa menyalin pubkey ke panel
     * lain.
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

        // ReleaseSignerCert tak punya field spesifik apa pun — capability
        // `package.release` implisit di payloadnya, dan release signer tak
        // mengenal quota.
        $data = $request->validate([
            ...CertFieldSpec::commonRules(),
            ...CertFieldSpec::rules(CertResolver::TYPE_RELEASE_SIGNER),
            'passphrase' => 'required|string|min:14',
            'holder_label' => 'nullable|string|max:255',
        ]);

        // Unlock-or-generate: envelope untuk cert_id ini sering SUDAH ada
        // (dibuat lewat POST /keys), dan `generate()` melempar kalau filenya
        // ada. Passphrase tetap wajib benar — kalau salah, pengajuan ditolak
        // alih-alih mengantre pubkey yang tak bisa dibuka pemiliknya sendiri.
        $vault = $this->vaultFor($data['cert_id']);
        if ($vault->exists()) {
            $key = $this->unlockSignerKey($data['cert_id'], $data['passphrase']);
            if ($key === null) {
                return response()->json(['message' => 'Passphrase key release signer salah — key untuk cert_id ini sudah ada, tapi tak bisa dibuka.'], 422);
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
                certType: CertResolver::TYPE_RELEASE_SIGNER,
                certId: $data['cert_id'],
                holderPubkey: $holderPubkey,
                productScope: $data['product_scope'],
                notBefore: $data['not_before'],
                notAfter: $data['not_after'],
                certFields: CertFieldSpec::build(CertResolver::TYPE_RELEASE_SIGNER, $data),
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

    public function store(Request $request): JsonResponse
    {
        $data = $request->validate([
            'release_id' => 'nullable|string|max:64',
            'product_id' => 'required|string|max:128',
            'version' => 'required|string|max:32',
            'artifact' => 'required|file|mimetypes:application/zip,application/x-zip-compressed,application/octet-stream',
            'artifact_format' => 'required|string|in:'.PackageRelease::FORMAT_PLUGIN_ZIP.','.PackageRelease::FORMAT_WIDGET_ZIP,
            'platform' => 'required|string|max:32',
            'min_kernel' => 'nullable|string|max:32',
            'max_kernel' => 'nullable|string|max:32',
            'source_protection' => 'required|string|in:'.PackageRelease::SOURCE_PROTECTION_NONE.','.PackageRelease::SOURCE_PROTECTION_PHP_LOADER_V1,
            'cert_id' => 'required|string|max:64',
            'passphrase' => 'required|string|min:14',
        ]);

        $key = $this->unlockSignerKey($data['cert_id'], $data['passphrase']);
        if ($key === null) {
            return response()->json(['message' => 'Key release signer belum dibuat untuk cert ini, atau passphrase salah.'], 422);
        }

        try {
            $release = $this->publisher->publish(
                // `nullable` berarti key-nya bisa TAK ADA sama sekali di hasil
                // validate(), bukan sekadar bernilai null — `$data['release_id']`
                // polos melempar "Undefined array key" dan membuat SETIAP publish
                // tanpa release_id eksplisit gagal dengan pesan yang menyesatkan.
                releaseId: ($data['release_id'] ?? null) ?: (string) Str::uuid(),
                productId: $data['product_id'],
                version: $data['version'],
                sourceZipPath: $request->file('artifact')->getRealPath(),
                artifactFormat: $data['artifact_format'],
                platform: $data['platform'],
                minKernel: $data['min_kernel'] ?? '0.0.0',
                maxKernel: $data['max_kernel'] ?? null,
                sourceProtection: $data['source_protection'],
                releaseSignerCertId: $data['cert_id'],
                releaseKey: $key,
                now: time(),
            );
        } catch (Throwable $e) {
            return response()->json(['message' => $e->getMessage()], 422);
        }

        return response()->json([...$release->toArray(), 'content_hash' => $release->contentHash()], 201);
    }

    public function withdraw(Request $request, string $releaseId): JsonResponse
    {
        $data = $request->validate([
            'reason_code' => 'required|string|max:64',
            'cert_id' => 'required|string|max:64',
            'passphrase' => 'required|string|min:14',
        ]);

        $key = $this->unlockSignerKey($data['cert_id'], $data['passphrase']);
        if ($key === null) {
            return response()->json(['message' => 'Key release signer belum dibuat untuk cert ini, atau passphrase salah.'], 422);
        }

        try {
            $withdrawal = $this->publisher->withdraw(
                withdrawalId: (string) Str::uuid(),
                releaseId: $releaseId,
                reasonCode: $data['reason_code'],
                releaseSignerCertId: $data['cert_id'],
                releaseKey: $key,
                now: time(),
            );
        } catch (Throwable $e) {
            return response()->json(['message' => $e->getMessage()], 422);
        }

        return response()->json([...$withdrawal->toArray(), 'content_hash' => $withdrawal->contentHash()], 201);
    }

    private function unlockSignerKey(string $certId, string $passphrase): ?UnlockedKey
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

    /** Satu envelope per cert_id, pola sama `DMarketOpsController::hotKeyVaultFor()`. */
    private function vaultFor(string $certId): HotKeyVault
    {
        $role = "release-signer/{$certId}";

        return new HotKeyVault(
            KeyEnvelope::ROLE_RELEASE_SIGNER,
            DomainSeparation::NETWORK_ID,
            KeyVaultPaths::envelope($role),
            MachineIdResolver::detect(),
            new FailedAttemptTracker(KeyVaultPaths::attempts($role)),
        );
    }
}
