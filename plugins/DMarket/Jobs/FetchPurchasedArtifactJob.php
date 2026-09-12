<?php

namespace App\Plugins\DMarket\Jobs;

use App\Commerce\Order\OrderRecords;
use App\Plugins\DMarket\Package\PackageDelivery;
use App\Plugins\DMarket\Package\PackageDeliveryService;
use Illuminate\Bus\Queueable;
use Illuminate\Contracts\Queue\ShouldBeUnique;
use Illuminate\Contracts\Queue\ShouldQueue;
use Illuminate\Foundation\Bus\Dispatchable;
use Illuminate\Queue\InteractsWithQueue;
use Illuminate\Queue\SerializesModels;
use Illuminate\Support\Facades\Log;

/**
 * Menarik byte artifact sesudah order buyer approved.
 *
 * WAJIB antrean, bukan inline di listener: pemanggilnya
 * (`LicenseOrderMailboxListener` (paket DMarket)) berjalan di dalam koneksi SSE `p2p:listen`, dan
 * satu tarikan blob bisa memakan hingga 30 detik per operasi baca
 * (`PULL_READ_TIMEOUT`) untuk berkas sampai 64 MB. Memblokir listener berarti
 * menunda SEMUA frame mailbox lain — termasuk pesan order pihak ketiga.
 *
 * Idempoten: `ArtifactFetcher` mengembalikan byte lokal yang sudah lolos verifikasi
 * tanpa menyentuh jaringan, jadi menjalankan job ini dua kali tidak menarik ulang.
 */
class FetchPurchasedArtifactJob implements ShouldBeUnique, ShouldQueue
{
    use Dispatchable, InteractsWithQueue, Queueable, SerializesModels;

    /**
     * Mailbox at-least-once: frame `order-approved` yang sama memang bisa mendarat
     * berkali-kali, dan tanpa ini tiap kedatangan mengantre job baru. Terlihat
     * langsung di uji lintas-host — dua job untuk satu order (yang kedua cuma
     * menemukan byte-nya sudah ada, tapi tetap kerja sia-sia).
     *
     * Angkanya HARUS melebihi umur terburuk job ini (3 × timeout 600 detik + jeda
     * mundur 60+300 ≈ 2160 detik), kalau tidak kuncinya kedaluwarsa selagi job masih
     * hidup dan duplikat lolos lagi. Konsekuensi arah sebaliknya diterima sadar:
     * worker yang mati di tengah jalan menahan dispatch yang sah sampai kunci ini
     * habis — jalur manual ("Tarik byte") tetap terbuka selama itu.
     */
    public int $uniqueFor = 2400;

    /** Cukup untuk 64 MB lewat jalur yang lambat, masih jauh di bawah timeout job default. */
    public int $timeout = 600;

    public int $tries = 3;

    /** Penjual bisa saja sedang offline saat approve — mundur agak jauh, bukan menyerah. */
    public array $backoff = [60, 300];

    public function __construct(public string $orderId) {}

    public function uniqueId(): string
    {
        return $this->orderId;
    }

    public function handle(PackageDeliveryService $delivery): void
    {
        $record = OrderRecords::find($this->orderId, 'buyer');
        if ($record === null) {
            return;
        }

        $result = $delivery->deliverForOrder($record);

        if ($result->state === PackageDelivery::STATE_VERIFIED) {
            return;
        }

        Log::info('FetchPurchasedArtifactJob: byte artifact belum didapat', [
            'order_id' => $this->orderId,
            'release_id' => $result->releaseId,
            'state' => $result->state,
            'retryable' => $result->retryable,
            'reason' => $result->reason,
            'attempts' => $result->attempts,
        ]);

        // Kegagalan yang layak diulang WAJIB mengembalikan job ke antrean sendiri.
        // `$tries`/`$backoff` di atas hanya berlaku kalau job dilepas atau melempar;
        // `PackageDeliveryService` sengaja tak pernah melempar (pemanggil lain butuh
        // catatannya), jadi tanpa `release()` di sini seluruh mekanisme coba-lagi mati
        // diam-diam — job "sukses" pada percobaan pertama dan byte tak pernah menyusul
        // sampai user menekan tombol manual. Dua keadaan paling lazim tepat sesudah
        // approve justru masuk sini: penjual belum online, dan metadata release masih
        // dalam perjalanan lewat feed katalog.
        if ($result->retryable && $this->attempts() < $this->tries) {
            $this->release($this->backoff[min($this->attempts(), count($this->backoff)) - 1] ?? 300);
        }
    }
}
