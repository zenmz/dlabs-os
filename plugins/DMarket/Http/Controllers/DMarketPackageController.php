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

/**
 * Layar "Paket & Instalasi" milik buyer — menerima byte artifact yang sudah
 * dibeli, memverifikasinya, lalu memasangnya.
 *
 * Terpisah dari `DMarketBuyerController` karena urusannya beda: yang itu katalog,
 * order, dan lisensi (hak pakai); yang ini bytes dan filesystem. Sama sekali tak
 * ada logic verifikasi baru di sini — semuanya memanggil kelas yang sudah dipakai
 * jalur CLI `package:fetch`/`package:install`, jadi keputusan untuk bytes yang
 * sama selalu identik lewat jalur mana pun (gate G7b).
 *
 * Daftarnya berangkat dari ENTITLEMENT, bukan dari order: paket yang berhak
 * dipasang adalah yang lisensinya aktif, dan lisensi bisa saja sampai lewat jalur
 * selain order di node ini. Order hanya dipakai untuk dua hal: endpoint penjual
 * (kandidat sumber byte) dan tempat mencatat riwayat percobaan.
 */
class DMarketPackageController extends Controller
{
    public function __construct(
        private readonly PackageStore $packages,
        private readonly PackageDeliveryService $delivery,
        private readonly ArtifactVerifier $verifier,
        private readonly PackageInstaller $installer,
        private readonly P2pService $p2p,
    ) {}

    /**
     * Ringkasan per produk yang lisensinya aktif. SENGAJA tak menjalankan
     * verifikasi byte di sini: itu sha256 atas berkas sampai 64 MB per baris,
     * terlalu mahal untuk daftar yang di-poll. Verifikasi penuh ada di `show()`.
     */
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

    /** Panel verifikasi satu release — di sinilah bytes benar-benar diperiksa. */
    public function show(string $releaseId): JsonResponse
    {
        $release = $this->packages->verifiedReleaseById($releaseId);

        if ($release === null) {
            return response()->json(['message' => 'Release tak dikenal atau belum lolos verifikasi metadata.'], 404);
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

    /**
     * Tarik byte sekarang (tombol coba lagi). Dijalankan sinkron — user yang
     * menekannya memang sedang menunggu jawabannya, beda dari jalur otomatis
     * sesudah order approved yang harus lewat antrean supaya tak memblok SSE.
     */
    public function fetch(string $releaseId): JsonResponse
    {
        $release = $this->packages->verifiedReleaseById($releaseId);

        if ($release === null) {
            return response()->json(['message' => 'Release tak dikenal atau belum lolos verifikasi metadata.'], 404);
        }

        // Paritas dengan `package:fetch`: percuma menarik sampai 64 MB untuk paket
        // yang toh akan ditolak `ArtifactVerifier` karena sudah ditarik penerbitnya.
        if ($this->packages->isWithdrawn($release->releaseId)) {
            return response()->json(['message' => 'Release ini sudah ditarik penerbitnya — byte-nya tak perlu ditarik lagi.'], 422);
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

    /**
     * Pasang paket. `PackageInstaller` memverifikasi ulang tepat sebelum menyentuh
     * filesystem, jadi tak ada jendela antara "terverifikasi" dan "dipasang".
     */
    public function install(string $releaseId): JsonResponse
    {
        $release = $this->packages->verifiedReleaseById($releaseId);

        if ($release === null) {
            return response()->json(['message' => 'Release tak dikenal atau belum lolos verifikasi metadata.'], 404);
        }

        if ($this->packages->isWithdrawn($release->releaseId)) {
            return response()->json(['message' => 'Release ini sudah ditarik penerbitnya — pemasangan baru diblokir.'], 422);
        }

        if (! $this->p2p->blobHas($release->artifactHash)) {
            return response()->json(['message' => 'Byte artifact belum ada di node ini — tarik dulu.'], 409);
        }

        try {
            $installed = $this->installer->install($release, $this->p2p->blobPath($release->artifactHash));
        } catch (Throwable $e) {
            return response()->json(['message' => $e->getMessage()], 422);
        }

        // Beda dari CLI `package:install` yang cuma mencetak hint: dari UI, paket
        // yang baru masuk harus benar-benar hidup tanpa user disuruh mengetik
        // `npm run build` sendiri.
        RebuildAssetsJob::enqueue("install {$installed['type']}:{$installed['slug']}");

        return response()->json(['ok' => true, ...$installed]);
    }

    /** Status rebuild sesudah install — kunci cache yang sama dengan DSystem. */
    public function rebuildStatus(): JsonResponse
    {
        return response()->json(Cache::get(RebuildAssetsJob::CACHE_KEY, ['state' => 'idle']));
    }

    /**
     * Order buyer terakhir untuk produk ini — sumber endpoint penjual sekaligus
     * tempat mencatat riwayat. Null itu sah (lisensi bisa datang tanpa order).
     *
     * Order yang BERAKHIR TANPA HAK dikecualikan. Kalau tidak, order yang dibatalkan
     * atau ditolak bisa terpilih sebagai "yang terakhir", lalu byte ditarik dari
     * penjual transaksi batal itu dan catatan pengiriman ditulis ke sana — dua-duanya
     * salah alamat, dan pada produk yang pernah dibeli dari lebih dari satu penjual
     * ia bahkan menunjuk pihak yang keliru.
     */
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
