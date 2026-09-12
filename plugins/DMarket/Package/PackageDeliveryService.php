<?php

namespace App\Plugins\DMarket\Package;

use App\Commerce\Order\Models\OrderRecord;
use App\Commerce\Order\OrderRecords;
use App\Services\P2pService;

/**
 * Menarik BYTE artifact untuk paket yang sudah dibeli, lalu mencatat hasilnya di
 * order terkait (`40-package-delivery.md` §"Delivery setelah approve").
 *
 * ARAHNYA BUYER MENARIK, bukan penjual mendorong — menyimpang dari langkah 3
 * dokumen (`blobSend`) dengan sengaja. Alasannya: `ArtifactFetcher` sudah punya
 * urutan sumber (lokal → peer penjual → mirror) dengan verifikasi yang seragam,
 * dan pihak yang paling berkepentingan mencoba lagi adalah buyer — kalau penjual
 * yang mendorong, buyer yang kebetulan offline saat approve tak punya cara
 * meminta ulang selain menunggu penjual berbaik hati. Push juga memaksa penjual
 * memuat hingga 64 MB (`MAX_BLOB`) ke memori untuk setiap order.
 *
 * Kelas ini TIDAK memasang apa pun. Batas yang dikunci dokumen tetap berlaku:
 * delivery berhenti di "byte terverifikasi ada di disk"; memasangnya adalah
 * tindakan sadar user lewat `PackageInstaller`.
 */
final class PackageDeliveryService
{
    public function __construct(
        private readonly PackageStore $packages,
        private readonly ArtifactFetcher $fetcher,
        private readonly P2pService $p2p,
    ) {}

    /**
     * Release yang akan dikirim untuk sebuah produk: terbaru yang terverifikasi,
     * belum ditarik, dan cocok platform host. `installableReleases()` sudah
     * mengurutkan `issued_at` menurun.
     */
    public function pickRelease(string $productId): ?PackageRelease
    {
        return $this->packages->installableReleases($productId, PackagePlatform::current())[0] ?? null;
    }

    /**
     * Jalur otomatis: order buyer yang baru saja approved. Produk & endpoint
     * penjualnya digali dari record itu sendiri.
     */
    public function deliverForOrder(OrderRecord $record): PackageDelivery
    {
        $productId = (string) (((array) ($record->request_json ?? []))['requested_product_id'] ?? '');
        $release = $productId === '' ? null : $this->pickRelease($productId);

        if ($release === null) {
            // Bukan kegagalan permanen: metadata release menumpang feed katalog dan
            // bisa saja belum mendarat / masih quarantined menunggu cert-nya. Dicatat
            // `pending` supaya UI menawarkan "coba lagi", bukan vonis merah.
            return $this->record($record, new PackageDelivery(
                state: PackageDelivery::STATE_PENDING,
                // Produk kosong = cacat data order, takkan membaik dengan diulang.
                // Release belum ada = metadata masih di perjalanan lewat feed katalog,
                // justru keadaan paling lazim tepat sesudah approve — WAJIB diulang,
                // kalau tidak byte-nya tak akan pernah menyusul tanpa klik manual.
                retryable: $productId !== '',
                reason: $productId === ''
                    ? 'Order ini tak menyebut produk yang dibeli.'
                    : "Belum ada release terverifikasi untuk {$productId} yang cocok platform ini.",
                updatedAt: time(),
            ));
        }

        $seller = OrderRecords::counterpartyOf($record);

        return $this->deliver($release, peers: $seller === '' ? [] : [$seller], record: $record);
    }

    /**
     * Tarik byte untuk satu release. Selalu mengembalikan catatan (tak pernah
     * melempar) supaya pemanggilnya — job antrean maupun tombol di UI — bisa
     * menampilkan sebab kegagalan apa adanya, bukan sekadar "gagal".
     *
     * `$record` opsional: paket bisa saja dimiliki tanpa order di node ini (mis.
     * lisensi core yang datang lewat jalur lain), dan itu bukan alasan untuk
     * menolak mengambil byte-nya — hanya berarti tak ada tempat mencatat.
     *
     * @param  string[]  $peers
     */
    public function deliver(PackageRelease $release, array $peers = [], ?OrderRecord $record = null): PackageDelivery
    {
        // Tandai "sedang ditarik" SEBELUM tarikan dimulai. Tarikan bisa memakan
        // menit-menit, dan kalau prosesnya mati di tengah jalan — worker dibunuh,
        // koneksi menggantung, DB terkunci — tanpa catatan awal ini order tak
        // meninggalkan jejak APA PUN: layar bilang byte belum diminta, padahal
        // percobaannya sudah terjadi dan gagal.
        if ($record !== null && PackageDelivery::of($record) === null) {
            $this->record($record, new PackageDelivery(
                state: PackageDelivery::STATE_PENDING,
                retryable: true,
                releaseId: $release->releaseId,
                artifactHash: $release->artifactHash,
                version: $release->version,
                reason: 'Byte sedang ditarik.',
                updatedAt: time(),
            ));
        }

        $result = $this->fetcher->fetch($release, peers: $peers);

        $delivery = new PackageDelivery(
            state: $result->ok ? PackageDelivery::STATE_VERIFIED : PackageDelivery::STATE_FAILED,
            retryable: ! $result->ok && $result->unreachable,
            releaseId: $release->releaseId,
            artifactHash: $release->artifactHash,
            version: $release->version,
            reason: $result->reason,
            source: $result->source,
            attempts: $result->attempts,
            updatedAt: time(),
        );

        return $record === null ? $delivery : $this->record($record, $delivery);
    }

    /**
     * Catatan pengiriman TIDAK PERNAH MUNDUR.
     *
     * Dua penulis bisa berjalan bersamaan untuk satu paket — job otomatis dan tombol
     * "Tarik byte" di UI. Tanpa aturan ini, yang selesai belakangan menang walau
     * kabarnya lebih buruk: job yang mulai duluan lalu gagal di detik ke-50 akan
     * menimpa keberhasilan tombol di detik ke-28, dan layar berkata "byte belum
     * didapat" untuk byte yang jelas-jelas ada di disk dan lolos verifikasi.
     * Selama byte-nya masih ada, keberhasilan yang sudah tercatat dipertahankan —
     * termasuk jejak ASAL-USUL-nya, yang kalau tidak akan tergantikan `lokal` oleh
     * pengambilan ulang mana pun.
     */
    private function record(OrderRecord $record, PackageDelivery $delivery): PackageDelivery
    {
        // Baca ulang: instance ini bisa saja sudah basi kalau penulis lain menyentuh
        // order yang sama sejak ia dimuat.
        $record->refresh();
        $previous = PackageDelivery::of($record);

        $previousStillHolds = $previous?->state === PackageDelivery::STATE_VERIFIED
            && $previous->artifactHash !== null
            && $previous->artifactHash === $delivery->artifactHash
            && $this->p2p->blobHas($previous->artifactHash);

        if ($previousStillHolds && ($delivery->state !== PackageDelivery::STATE_VERIFIED || $delivery->source === ArtifactFetcher::SOURCE_LOCAL)) {
            return $previous;
        }

        $delivery->writeTo($record);

        return $delivery;
    }
}
