<?php

namespace App\Http\Controllers\Workspace;

use App\Http\Controllers\Controller;
use App\Licensing\Runtime\GateReadiness;
use App\Licensing\Runtime\LicenseFreshness;
use App\Licensing\Runtime\LicenseService;
use App\Licensing\Store\LicenseStore;
use App\Licensing\Store\Models\StoredIssuerEvent;
use Illuminate\Http\Request;

/**
 * `/api/licenses/*` — introspeksi License Forest + gerbang runtime.
 * Single-user/localhost, tanpa auth (sesuai arsitektur repo).
 *
 * Ini BUKAN endpoint read-only: `decision()` yang GET pun MENULIS —
 * `LicenseService::status()` menurunkan ke
 * `TrialService::evaluate()` yang memajukan high-water mark jam (paling sering
 * sekali per menit). Efeknya jinak, tapi jangan diperlakukan sebagai endpoint
 * tanpa efek samping. Yang benar-benar mengubah keadaan bermakna —
 * MEMULAI masa coba — dipisah ke `requireDecision()` yang POST.
 */
class LicensingController extends Controller
{
    public function __construct(
        private readonly LicenseStore $store,
        private readonly LicenseService $license,
        private readonly LicenseFreshness $freshness,
        private readonly GateReadiness $gate,
    ) {}

    /**
     * Ikut MENULIS satu baris pengamatan per hari (`GateReadiness::snapshotToday()`).
     * Bukan pelanggaran kontrak baru — docblock kelas ini sudah mencatat bahwa
     * endpoint status pun menulis (high-water mark jam milik TrialService) —
     * tapi disebut eksplisit supaya tak jadi kejutan. Jalur inilah yang dilewati
     * tiap kali desktop boot, jadi jejaknya lahir dari pemakaian, bukan cron
     * (repo ini sengaja tak punya scheduler).
     */
    public function status()
    {
        $this->gate->snapshotToday();

        return response()->json([
            ...$this->store->statusSummary(),
            // Dibaca kernel/license/restrictedShell.js. Server yang memutuskan,
            // bukan konstanta frontend yang bisa diubah lewat devtools.
            'core_gate' => (bool) config('licensing.core_gate', false),
            // Sumber TUNGGAL daftar permukaan pemulihan. Disimpan di server (bukan
            // konstanta frontend) supaya `GateReadiness` bisa menghitung dampak
            // pengarmiran dari daftar yang sama persis.
            'recovery_surfaces' => array_values((array) config('licensing.recovery_surfaces', [])),
            'freshness' => $this->freshness->summary(),
        ]);
    }

    public function entitlement(string $productId)
    {
        $record = $this->store->entitlementFor($productId);

        return response()->json($record ?? ['state' => 'absent', 'product_id' => $productId]);
    }

    /** Bentuk `LicenseDecision` (status+allowed) — dikonsumsi `ctx.license` frontend, beda dari `entitlement()` yang murni row mentah debug. */
    public function decision(string $productId)
    {
        return response()->json($this->license->status($productId)->toArray());
    }

    /**
     * Gerbang: sama seperti `decision()` tapi masa coba boleh membuka pintu —
     * dan, kalau produk ini menawarkannya dan belum pernah dicoba, DIMULAI di
     * sini. Karena itu POST, bukan GET: memulai trial mengubah keadaan, dan
     * `decision()` harus tetap aman dipanggil berkali-kali oleh layar status.
     */
    public function requireDecision(Request $request, string $productId)
    {
        // Endpoint ini di luar proteksi CSRF (kernel memanggilnya lewat fetch,
        // bukan form Blade), jadi tanpa syarat ini situs mana pun yang kebetulan
        // dibuka user bisa memicunya dengan POST sederhana — dan membakar masa
        // coba sebuah produk yang belum pernah dibuka. Header custom memaksa
        // preflight CORS, yang tak akan lolos dari origin lain.
        if ($request->header('X-Requested-With') !== 'XMLHttpRequest') {
            return response()->json(['message' => 'Permintaan gerbang lisensi harus datang dari workspace ini.'], 403);
        }

        return response()->json($this->license->require($productId)->toArray());
    }

    public function events(Request $request)
    {
        $issuer = $request->query('issuer');
        if ($issuer === null) {
            return response()->json(['message' => 'Query param "issuer" wajib diisi.'], 422);
        }

        $events = StoredIssuerEvent::query()
            ->where('issuer_pubkey', $issuer)
            ->orderBy('sequence')
            ->get(['event_hash', 'sequence', 'action', 'status', 'license_commitment', 'issued_at']);

        return response()->json($events);
    }
}
