<?php

namespace App\Http\Controllers\Workspace;

use App\Http\Controllers\Controller;
use App\Licensing\Runtime\GateReadiness;
use App\Licensing\Runtime\LicenseFreshness;
use App\Licensing\Runtime\LicenseService;
use App\Licensing\Store\LicenseStore;
use App\Licensing\Store\Models\StoredIssuerEvent;
use Illuminate\Http\Request;

/** `/api/licenses/*` — License Forest introspection and runtime gate; GET `decision()` still writes via the trial clock. */
class LicensingController extends Controller
{
    public function __construct(
        private readonly LicenseStore $store,
        private readonly LicenseService $license,
        private readonly LicenseFreshness $freshness,
        private readonly GateReadiness $gate,
    ) {}

    /** Licence status summary for the frontend kernel (restrictedShell.js, License Center). */
    public function status()
    {
        return response()->json([
            ...$this->store->statusSummary(),
            // Read by kernel/license/restrictedShell.js; the server decides, not a frontend constant.
            'core_gate' => (bool) config('licensing.core_gate', false),
            // Single source of the recovery-surface list, shared with `GateReadiness`.
            'recovery_surfaces' => array_values((array) config('licensing.recovery_surfaces', [])),
            'freshness' => $this->freshness->summary(),
        ]);
    }

    /** Records one gate-readiness row per day (`GateReadiness::snapshotToday()`); POST because it mutates. */
    public function snapshot()
    {
        return response()->json($this->gate->snapshotToday());
    }

    public function entitlement(string $productId)
    {
        $record = $this->store->entitlementFor($productId);

        return response()->json($record ?? ['state' => 'absent', 'product_id' => $productId]);
    }

    /** `LicenseDecision` shape (status+allowed) for the frontend `ctx.license`; unlike `entitlement()`, which returns the raw debug row. */
    public function decision(string $productId)
    {
        return response()->json($this->license->status($productId)->toArray());
    }

    /** Like `decision()` but a trial may open the gate and is started here if offered; POST because it mutates state. */
    public function requireDecision(Request $request, string $productId)
    {
        // Outside CSRF protection; the custom header forces a CORS preflight so other origins cannot burn a trial.
        if ($request->header('X-Requested-With') !== 'XMLHttpRequest') {
            return response()->json(['message' => 'License gate requests must come from this workspace.'], 403);
        }

        return response()->json($this->license->require($productId)->toArray());
    }

    public function events(Request $request)
    {
        $issuer = $request->query('issuer');
        if ($issuer === null) {
            return response()->json(['message' => 'Query param "issuer" is required.'], 422);
        }

        $events = StoredIssuerEvent::query()
            ->where('issuer_pubkey', $issuer)
            ->orderBy('sequence')
            ->get(['event_hash', 'sequence', 'action', 'status', 'license_commitment', 'issued_at']);

        return response()->json($events);
    }
}
