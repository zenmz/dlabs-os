<?php

namespace App\Plugins\DMarket\Http\Controllers;

use App\Commerce\Order\Models\OrderRecord;
use App\Commerce\Order\OrderRecords;
use App\Commerce\Order\OrderStatus;
use App\Http\Controllers\Controller;
use App\Jobs\RebuildAssetsJob;
use App\Licensing\Store\Models\EntitlementCacheRecord;
use App\Plugins\DMarket\Package\ArtifactVerifier;
use App\Plugins\DMarket\Package\PackageDelivery;
use App\Plugins\DMarket\Package\PackageDeliveryService;
use App\Plugins\DMarket\Package\PackageInstaller;
use App\Plugins\DMarket\Package\PackagePlatform;
use App\Plugins\DMarket\Package\PackageStore;
use App\Services\P2pService;
use Illuminate\Http\JsonResponse;
use Illuminate\Support\Facades\Cache;
use Throwable;

/** Buyer "Packages & Installation" screen; verification is delegated to the same classes as the `package:fetch`/`package:install` CLI. */
class DMarketPackageController extends Controller
{
    public function __construct(
        private readonly PackageStore $packages,
        private readonly PackageDeliveryService $delivery,
        private readonly ArtifactVerifier $verifier,
        private readonly PackageInstaller $installer,
        private readonly P2pService $p2p,
    ) {}

    /** Per-product summary for active licenses; no byte verification here (sha256 over up to 64 MB per row is too costly for a polled list). */
    public function index(): JsonResponse
    {
        $platform = PackagePlatform::current();

        $productIds = EntitlementCacheRecord::query()
            ->where('state', 'active')
            ->pluck('product_id')
            ->unique()
            ->values();

        $items = $productIds->map(function (string $productId) {
            $release = $this->delivery->pickRelease($productId);
            $order = $this->latestOrderFor($productId);
            $record = $order === null ? null : PackageDelivery::of($order);

            return [
                'product_id' => $productId,
                'release' => $release?->toArray(),
                'byte_ready' => $release !== null && $this->p2p->blobHas($release->artifactHash),
                'withdrawn' => $release !== null && $this->packages->isWithdrawn($release->releaseId),
                'has_release' => $release !== null,
                'delivery' => $record?->toArray(),
                'order_id' => $order?->order_id,
            ];
        })->all();

        return response()->json([
            'platform' => $platform,
            'kernel_version' => (string) config('workspace.kernel_version'),
            'packages' => $items,
            'quarantine' => $this->packages->statusSummary(),
        ]);
    }

    /** Verification panel for one release; the only place bytes are actually checked. */
    public function show(string $releaseId): JsonResponse
    {
        $release = $this->packages->verifiedReleaseById($releaseId);

        if ($release === null) {
            return response()->json(['message' => 'Unknown release or metadata not yet verified.'], 404);
        }

        $hasBytes = $this->p2p->blobHas($release->artifactHash);
        $verify = $hasBytes
            ? $this->verifier->verify(
                $release,
                $this->p2p->blobPath($release->artifactHash),
                PackagePlatform::current(),
                (string) config('workspace.kernel_version'),
            )
            : null;

        return response()->json([
            'release' => $release->toArray(),
            'byte_ready' => $hasBytes,
            'withdrawn' => $this->packages->isWithdrawn($release->releaseId),
            'verified' => $verify?->valid ?? false,
            'verify_reason' => $verify?->reason,
            'missing_refs' => $verify?->missingRefs,
            'installable' => ($verify?->valid ?? false) && ! $this->packages->isWithdrawn($release->releaseId),
        ]);
    }

    /** Fetch bytes now (retry button); synchronous because the user is waiting, unlike the queued post-approval path. */
    public function fetch(string $releaseId): JsonResponse
    {
        $release = $this->packages->verifiedReleaseById($releaseId);

        if ($release === null) {
            return response()->json(['message' => 'Unknown release or metadata not yet verified.'], 404);
        }

        // parity with `package:fetch`: a withdrawn release would be rejected by ArtifactVerifier anyway
        if ($this->packages->isWithdrawn($release->releaseId)) {
            return response()->json(['message' => 'This release was withdrawn by its publisher — no need to fetch its bytes.'], 422);
        }

        $order = $this->latestOrderFor($release->productId);
        $seller = $order === null ? '' : OrderRecords::counterpartyOf($order);

        try {
            $result = $this->delivery->deliver(
                $release,
                peers: $seller === '' ? [] : [$seller],
                record: $order,
            );
        } catch (Throwable $e) {
            return response()->json(['message' => $e->getMessage()], 502);
        }

        return response()->json($result->toArray(), $result->state === PackageDelivery::STATE_VERIFIED ? 200 : 409);
    }

    /** Install; `PackageInstaller` re-verifies right before touching the filesystem. */
    public function install(string $releaseId): JsonResponse
    {
        $release = $this->packages->verifiedReleaseById($releaseId);

        if ($release === null) {
            return response()->json(['message' => 'Unknown release or metadata not yet verified.'], 404);
        }

        if ($this->packages->isWithdrawn($release->releaseId)) {
            return response()->json(['message' => 'This release was withdrawn by its publisher — new installs are blocked.'], 422);
        }

        if (! $this->p2p->blobHas($release->artifactHash)) {
            return response()->json(['message' => 'Artifact bytes are not on this node yet — fetch them first.'], 409);
        }

        try {
            $installed = $this->installer->install($release, $this->p2p->blobPath($release->artifactHash));
        } catch (Throwable $e) {
            return response()->json(['message' => $e->getMessage()], 422);
        }

        // unlike the CLI hint, the UI must leave the new package live without the user running `npm run build`
        RebuildAssetsJob::enqueue("install {$installed['type']}:{$installed['slug']}");

        return response()->json(['ok' => true, ...$installed]);
    }

    /** Rebuild status after install; same cache key as DSystem. */
    public function rebuildStatus(): JsonResponse
    {
        return response()->json(Cache::get(RebuildAssetsJob::CACHE_KEY, ['state' => 'idle']));
    }

    /** Latest buyer order for the product (seller endpoint source and attempt history); orders that ended without entitlement are excluded. Null is valid. */
    private function latestOrderFor(string $productId): ?OrderRecord
    {
        return OrderRecord::query()
            ->where('role', 'buyer')
            ->whereNotIn('status', [
                OrderStatus::Cancelled->value,
                OrderStatus::Rejected->value,
                OrderStatus::Expired->value,
            ])
            ->latest()
            ->get()
            ->first(fn (OrderRecord $r) => (((array) ($r->request_json ?? []))['requested_product_id'] ?? null) === $productId);
    }
}
