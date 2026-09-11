<?php

namespace App\Plugins\DMarketOps\Http\Controllers;

use App\Http\Controllers\Controller;
use App\Licensing\Capability;
use App\Licensing\DomainSeparation;
use App\Licensing\Store\RootPolicyStore;
use App\Plugins\DMarketOps\Models\SigningRequest;
use DLabs\DMarketLicensingKit\Issuance\CertFieldSpec;
use DLabs\DMarketLicensingKit\Issuance\CertIssuanceCeremony;
use DLabs\DMarketLicensingKit\Issuance\CertIssuanceConflictException;
use DLabs\DMarketLicensingKit\Issuance\SigningRequestConflictException;
use DLabs\DMarketLicensingKit\Issuance\SigningRequestDraft;
use DLabs\DMarketLicensingKit\Issuance\SigningRequestQueue;
use DLabs\DMarketLicensingKit\KeyVault\FailedAttemptTracker;
use DLabs\DMarketLicensingKit\KeyVault\HotKeyVault;
use DLabs\DMarketLicensingKit\KeyVault\MachineId\MachineIdResolver;
use DLabs\DMarketLicensingKit\KeyVault\Support\CertVaultRole;
use DLabs\DMarketLicensingKit\KeyVault\Support\KeyVaultPaths;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;
use InvalidArgumentException;
use RuntimeException;

/**
 * PROTOTIPE — sengaja insecure DI SISI "kapan/di mana key digenerate"
 * (gerbang `LICENSING_INSECURE_UI_BOOTSTRAP`, server-side bukan device asli
 * operator). Concern TERPISAH dari itu: key yang dihasilkan TETAP dienkripsi
 * passphrase (Argon2id + XChaCha20-Poly1305 + machine-id) via `HotKeyVault` —
 * skema PRODUKSI yang sudah ada (45-key-protection.md), bukan dibuat baru.
 *
 * "Ajukan" (store — generate+wrap key sendiri, TANPA root_signers apa pun) dan
 * "terbitkan" (issue, root Council menandatangani) DIPISAH jadi 2 endpoint —
 * supaya `store()` bisa diganti/ditambah sumbernya jadi P2P mailbox listener
 * (source=p2p, pubkey dari luar) tanpa mengubah `issue()` sama sekali.
 *
 * Antrean ini menampung KETIGA cert type (operational-signer, reseller,
 * release-signer). Pengaju bisa datang dari dua arah: form plugin ini (mode
 * passphrase — key digenerate di sini) atau plugin pemilik key lewat
 * `SigningRequestQueue` (mode holder_pubkey — key sudah ada di vault-nya).
 */
class DMarketOpsController extends Controller
{
    public function __construct(
        private readonly CertIssuanceCeremony $ceremony,
        private readonly RootPolicyStore $rootPolicyStore,
        private readonly SigningRequestQueue $queue,
    ) {}

    public function status(): JsonResponse
    {
        return response()->json([
            'bootstrapped' => count($this->rootPolicyStore->current()->rootKeys) > 0,
            'insecure_mode_enabled' => (bool) config('licensing.allow_insecure_ui_bootstrap'),
            // Enum tertutup App\Licensing\Capability — dibocorkan supaya UI bisa
            // jadi pemilih (bukan input teks pisah-koma) tanpa mendup daftarnya.
            'capabilities' => array_map(fn (Capability $c) => $c->value, Capability::cases()),
            'cert_types' => CertFieldSpec::TYPES,
            'license_kinds' => CertFieldSpec::LICENSE_KINDS,
        ]);
    }

    public function index(): JsonResponse
    {
        return response()->json([
            'requests' => SigningRequest::query()->latest()->get(),
        ]);
    }

    /**
     * Fase 1 — ajukan. Tak ada root_signers/root ceremony di sini.
     *
     * Dua mode saling eksklusif:
     * - `passphrase` → generate+wrap key MILIK PEMOHON SENDIRI (pola CLI
     *   `key:issue {role}`: yang nanti pegang key ya yang set passphrase-nya).
     * - `holder_pubkey` → key sudah dibuat di tempat lain (plugin pemilik key,
     *   nanti juga P2P), antrean cuma mencatat pubkey-nya.
     */
    public function store(Request $request): JsonResponse
    {
        // Dua fase: aturan field spesifik baru bisa ditentukan setelah tahu tipenya.
        $certType = $request->validate(['cert_type' => CertFieldSpec::certTypeRule()])['cert_type'];

        $data = $request->validate([
            ...CertFieldSpec::commonRules(),
            ...CertFieldSpec::rules($certType),
            'holder_label' => 'nullable|string|max:255',
            'passphrase' => 'required_without:holder_pubkey|nullable|string|min:14',
            'holder_pubkey' => 'required_without:passphrase|nullable|string|size:64|regex:/^[0-9a-f]{64}$/',
        ]);

        $holderPubkey = $data['holder_pubkey'] ?? null;
        if ($holderPubkey === null) {
            $vault = $this->hotKeyVaultFor($certType, $data['cert_id']);
            try {
                $holderPubkey = $vault->generate($data['passphrase'])->publicKeyHex;
            } catch (RuntimeException $e) {
                return response()->json(['message' => $e->getMessage()], 409);
            }
        }

        try {
            $enqueued = $this->queue->enqueue(new SigningRequestDraft(
                certType: $certType,
                certId: $data['cert_id'],
                holderPubkey: $holderPubkey,
                productScope: $data['product_scope'],
                notBefore: $data['not_before'],
                notAfter: $data['not_after'],
                certFields: CertFieldSpec::build($certType, $data),
                holderLabel: $data['holder_label'] ?? null,
                source: SigningRequest::SOURCE_LOCAL,
            ));
        } catch (SigningRequestConflictException $e) {
            return response()->json(['message' => $e->getMessage()], 409);
        }

        // Kembalikan row utuh (bukan ringkasan queue) — FE memakainya langsung
        // untuk menambah kartu ke daftar antrean tanpa refetch.
        return response()->json(
            SigningRequest::query()->where('request_id', $enqueued['request_id'])->first(),
            201,
        );
    }

    /** Vault hot-key pemegang cert, satu envelope file per cert_id (bukan slot tunggal). */
    private function hotKeyVaultFor(string $certType, string $certId): HotKeyVault
    {
        $path = CertVaultRole::path($certType, $certId);

        return new HotKeyVault(
            CertVaultRole::envelopeRole($certType),
            DomainSeparation::NETWORK_ID,
            KeyVaultPaths::envelope($path),
            MachineIdResolver::detect(),
            new FailedAttemptTracker(KeyVaultPaths::attempts($path)),
        );
    }

    /** Fase 2 — tinjau & terbitkan. Root Council menandatangani. */
    public function issue(Request $request, string $requestId): JsonResponse
    {
        if (! config('licensing.allow_insecure_ui_bootstrap')) {
            return response()->json(['message' => 'Terbitkan cert UI nonaktif — prototipe insecure, cuma untuk lingkungan latihan/Docker, JANGAN aktifkan di produksi.'], 403);
        }

        $signingRequest = SigningRequest::query()->where('request_id', $requestId)->firstOrFail();
        if ($signingRequest->status !== SigningRequest::STATUS_PENDING) {
            return response()->json(['message' => "Request berstatus \"{$signingRequest->status}\" — cuma request pending yang bisa diterbitkan."], 409);
        }

        $data = $request->validate([
            'root_signers' => 'required|array|min:1',
            'root_signers.*.holder' => 'required|string',
            'root_signers.*.passphrase' => 'required|string',
        ]);

        $certFields = [
            'cert_id' => $signingRequest->cert_id,
            'not_before' => $signingRequest->not_before,
            'not_after' => $signingRequest->not_after,
            'product_scope' => $signingRequest->product_scope,
            ...($signingRequest->cert_fields ?? []),
        ];

        try {
            $result = $this->ceremony->issue($signingRequest->cert_type, $certFields, $data['root_signers'], $signingRequest->holder_pubkey);
        } catch (CertIssuanceConflictException|InvalidArgumentException|RuntimeException $e) {
            $signingRequest->update([
                'status' => SigningRequest::STATUS_FAILED,
                'error_message' => $e->getMessage(),
            ]);

            return response()->json(['message' => $e->getMessage()], $e instanceof CertIssuanceConflictException ? 409 : 422);
        }

        $signingRequest->update([
            'status' => SigningRequest::STATUS_ISSUED,
            'result' => $result,
            'error_message' => null,
        ]);

        return response()->json($signingRequest);
    }

    public function destroy(string $requestId): JsonResponse
    {
        $signingRequest = SigningRequest::query()->where('request_id', $requestId)->firstOrFail();
        if ($signingRequest->status !== SigningRequest::STATUS_PENDING) {
            return response()->json(['message' => "Request berstatus \"{$signingRequest->status}\" tidak bisa dihapus — cuma pending."], 409);
        }

        // Request batal -> key terenkripsi utk cert_id ini jadi yatim, tak
        // ada gunanya lagi (cert tak jadi terbit) — bersihkan filenya. Path
        // WAJIB diturunkan dari cert_type: hardcode `operational-signer/` akan
        // menghapus envelope cert lain yang kebetulan senama.
        $path = CertVaultRole::path($signingRequest->cert_type, $signingRequest->cert_id);
        foreach ([KeyVaultPaths::envelope($path), KeyVaultPaths::attempts($path)] as $file) {
            if (is_file($file)) {
                unlink($file);
            }
        }

        $signingRequest->delete();

        return response()->json(['message' => 'Request dibatalkan.']);
    }
}
