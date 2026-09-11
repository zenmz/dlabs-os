<?php

namespace App\Plugins\DMarketCatalog\Http\Controllers;

use App\Http\Controllers\Controller;
use App\Licensing\Catalog\MarketStore;
use App\Licensing\Cert\SignerEndpointBinding;
use App\Licensing\DomainSeparation;
use App\Licensing\Store\CertResolver;
use App\Licensing\Store\Models\StoredProductDefinition;
use App\Licensing\Store\Models\StoredVendorOffer;
use App\Services\P2pService;
use DLabs\DMarketLicensingKit\Catalog\CatalogPublishService;
use DLabs\DMarketLicensingKit\KeyVault\EnvelopeDecryptionException;
use DLabs\DMarketLicensingKit\KeyVault\FailedAttemptTracker;
use DLabs\DMarketLicensingKit\KeyVault\HotKeyVault;
use DLabs\DMarketLicensingKit\KeyVault\MachineId\MachineIdResolver;
use DLabs\DMarketLicensingKit\KeyVault\Support\CertVaultRole;
use DLabs\DMarketLicensingKit\KeyVault\Support\KeyVaultPaths;
use DLabs\DMarketLicensingKit\KeyVault\UnlockedKey;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;
use Illuminate\Support\Facades\Http;
use Illuminate\Support\Str;
use Throwable;

/**
 * HTTP glue admin katalog → `CatalogPublishService` (32-market-catalog-and-discovery.md).
 * Unlock signer via passphrase pola `DMarketOpsController`.
 *
 * `SignerEndpointBinding` cuma butuh SATU signature (signer key — opsi (a),
 * lihat docblock `SignerEndpointBinding`), dihitung LANGSUNG di
 * sini pakai `UnlockedKey` hasil unlock passphrase — admin tak perlu kirim
 * signature apa pun lagi. `endpoint_id`/`encryption_pubkey` binding DI-RESOLVE
 * otomatis dari identitas P2P device ini kalau tak diisi eksplisit.
 */
class DMarketCatalogController extends Controller
{
    public function __construct(
        private readonly CatalogPublishService $publisher,
        private readonly MarketStore $market,
        private readonly P2pService $p2p,
    ) {}

    public function status(): JsonResponse
    {
        return response()->json($this->market->statusSummary());
    }

    public function index(): JsonResponse
    {
        return response()->json([
            'products' => StoredProductDefinition::query()->latest('published_at')->get(),
            'offers' => StoredVendorOffer::query()->latest('valid_from')->get(),
        ]);
    }

    public function storeProduct(Request $request): JsonResponse
    {
        $data = $request->validate([
            'product_id' => 'required|string|max:128',
            'display_name' => 'required|string|max:255',
            'description' => 'nullable|string|max:2000',
            'available_kinds' => 'required|array|min:1',
            'available_kinds.*' => 'string|in:lifetime,subscription',
            'allowed_terms_days' => 'nullable|array',
            'allowed_terms_days.*' => 'integer|min:1',
            'min_kernel' => 'nullable|string|max:32',
            'max_kernel' => 'nullable|string|max:32',
            'terms_version' => 'required|string|max:32',
            'terms_hash' => 'required|string|max:128',
            'status' => 'required|string|in:active,retired',
            'catalog_version' => 'nullable|integer|min:1',
            'cert_id' => 'required|string|max:64',
            'passphrase' => 'required|string|min:14',
        ]);

        $key = $this->unlockSignerKey($data['cert_id'], $data['passphrase']);
        if ($key === null) {
            return response()->json(['message' => 'Key operational signer belum siap atau passphrase salah.'], 422);
        }

        try {
            $product = $this->publisher->publishProduct(
                productId: $data['product_id'],
                displayName: $data['display_name'],
                description: $data['description'] ?? '',
                availableKinds: $data['available_kinds'],
                allowedTermsDays: $data['allowed_terms_days'] ?? null,
                minKernel: $data['min_kernel'] ?? '0.0.0',
                maxKernel: $data['max_kernel'] ?? null,
                termsVersion: $data['terms_version'],
                termsHash: $data['terms_hash'],
                status: $data['status'],
                catalogVersion: $data['catalog_version'] ?? 1,
                publisherCertId: $data['cert_id'],
                publisherKey: $key,
                now: time(),
            );
        } catch (Throwable $e) {
            return response()->json(['message' => $e->getMessage()], 422);
        }

        return response()->json($product->toArray(), 201);
    }

    public function storeOffer(Request $request): JsonResponse
    {
        $data = $request->validate([
            'offer_id' => 'required|string|max:128',
            'product_id' => 'required|string|max:128',
            'kind' => 'required|string|in:lifetime,subscription',
            'term_days' => 'nullable|integer|min:1',
            'currency' => 'required|string|max:8',
            'amount_minor' => 'required|integer|min:0',
            'note' => 'nullable|string|max:1000',
            'valid_days' => 'nullable|integer|min:1',
            'cert_id' => 'required|string|max:64',
            'passphrase' => 'required|string|min:14',
            'binding' => 'required|array',
            'binding.binding_id' => 'nullable|string|max:64',
            'binding.endpoint_id' => 'nullable|string|max:64',
            'binding.encryption_pubkey' => 'nullable|string|max:64',
            'binding.binding_sequence' => 'nullable|integer|min:1',
            'binding.not_before' => 'nullable|integer',
            'binding.not_after' => 'nullable|integer',
        ]);

        $key = $this->unlockSignerKey($data['cert_id'], $data['passphrase']);
        if ($key === null) {
            return response()->json(['message' => 'Key operational signer belum siap atau passphrase salah.'], 422);
        }

        $identity = $this->resolveLocalIdentity();
        $endpointId = $data['binding']['endpoint_id'] ?? $identity['endpoint_id'] ?? null;
        $encryptionPubkey = $data['binding']['encryption_pubkey'] ?? $identity['encryption_pubkey'] ?? null;
        if ($endpointId === null || $encryptionPubkey === null) {
            return response()->json(['message' => 'endpoint_id/encryption_pubkey binding tak diisi & identitas P2P device ini belum siap di-resolve otomatis.'], 409);
        }

        $now = time();
        $binding = $this->buildSignedBinding($data['binding'], $data['cert_id'], $endpointId, $encryptionPubkey, $key, $now);

        try {
            $offer = $this->publisher->publishOffer(
                offerId: $data['offer_id'],
                sellerCertId: $data['cert_id'],
                productId: $data['product_id'],
                kind: $data['kind'],
                termDays: $data['term_days'] ?? null,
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

    /**
     * Bangun `SignerEndpointBinding` — cuma signature signer key yang dihitung
     * (signingBytes() TAK memuat field signature — lihat SignedStruct); placeholder
     * `''` di objek pertama aman sekadar menghitung signingBytes().
     */
    private function buildSignedBinding(array $bindingInput, string $certId, string $endpointId, string $encryptionPubkey, UnlockedKey $signerKey, int $now): SignerEndpointBinding
    {
        $bindingId = $bindingInput['binding_id'] ?? (string) Str::uuid();
        $bindingSequence = $bindingInput['binding_sequence'] ?? 1;
        $notBefore = $bindingInput['not_before'] ?? $now;
        $notAfter = $bindingInput['not_after'] ?? $now + 365 * 86400;

        $unsigned = new SignerEndpointBinding(
            networkId: DomainSeparation::NETWORK_ID,
            bindingId: $bindingId,
            signerCertId: $certId,
            signerPubkey: $signerKey->publicKeyHex,
            endpointId: $endpointId,
            encryptionPubkey: $encryptionPubkey,
            bindingSequence: $bindingSequence,
            notBefore: $notBefore,
            notAfter: $notAfter,
            signatureBySignerKey: '',
        );

        return new SignerEndpointBinding(
            networkId: DomainSeparation::NETWORK_ID,
            bindingId: $bindingId,
            signerCertId: $certId,
            signerPubkey: $signerKey->publicKeyHex,
            endpointId: $endpointId,
            encryptionPubkey: $encryptionPubkey,
            bindingSequence: $bindingSequence,
            notBefore: $notBefore,
            notAfter: $notAfter,
            signatureBySignerKey: $signerKey->sign($unsigned->signingBytes()),
        );
    }

    /**
     * Envelope operational signer disimpan PER cert_id (`operational-signer/{cert_id}`),
     * BUKAN slot global tunggal — key digenerate lewat alur "ajukan" UI
     * (`DMarketOpsController`), satu envelope per cert_id. Cert yang dipakai
     * storeProduct/storeOffer SELALU dipilih via `cert_id` di request, jadi
     * key-nya juga di-unlock dari path itu.
     *
     * Path & role envelope diturunkan `CertVaultRole`, satu sumber bersama
     * controller lain dan CLI (`UnlocksKey`).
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
