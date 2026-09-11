<?php

namespace App\Licensing\Runtime;

use App\Licensing\Store\LicenseStore;
use App\Licensing\Store\Models\LicenseCheckpointRecord;
use App\Licensing\Store\Models\StoredAuthorityEvent;
use App\Licensing\Store\Models\StoredIssuerEvent;

/**
 * Status turunan `stale`/`forked` — docs/10-planning/50-dmarket/50-license/
 * 50-runtime-enforcement.md §"Cache dan offline".
 *
 * **`stale` di sisi buyer adalah INDIKATOR, bukan gerbang.** Dokumen tegas soal
 * ini: syarat kesegaran ≤24 jam hanya mengikat aksi issuance privileged; buyer
 * runtime tidak memakainya. Lisensi yang pernah terverifikasi tetap boleh jalan
 * offline — kalau tidak, mencabut listrik internet sama dengan mencabut lisensi
 * yang sudah dibayar. Yang berubah saat basi hanyalah apa yang ditampilkan.
 *
 * **`forked` sudah punya mesinnya** (`ForkDetector` + `EntitlementState::
 * Quarantined` + reason `license-level-fork`); yang belum ada adalah
 * memunculkannya sebagai keadaan yang bisa dibaca manusia. Itu yang ditambahkan
 * di sini — bukan aturan baru.
 */
final class LicenseFreshness
{
    /** Di atas ini, tampilan menyebut datanya basi. Bukan batas penolakan. */
    public const int STALE_AFTER_SECONDS = 86400;

    public function __construct(private readonly LicenseStore $store) {}

    public function summary(): array
    {
        $lastSync = $this->lastMeshSyncAt();
        $age = $lastSync === null ? null : max(0, time() - $lastSync);

        $forkedIssuers = $this->store->forkedIssuers();
        $forkedAuthorities = $this->store->forkedAuthorities();

        return [
            'last_mesh_sync_at' => $lastSync,
            'age_seconds' => $age,
            // Belum pernah sinkron sama sekali juga dihitung basi — "tak ada
            // kabar" bukan kabar baik, dan menampilkannya sebagai segar akan
            // menyembunyikan node yang memang tak pernah tersambung mesh.
            'stale' => $lastSync === null || $age > self::STALE_AFTER_SECONDS,
            'stale_after_seconds' => self::STALE_AFTER_SECONDS,
            'forked' => $forkedIssuers !== [] || $forkedAuthorities !== [],
            'forked_issuers' => $forkedIssuers,
            'forked_authorities' => $forkedAuthorities,
        ];
    }

    /**
     * Kapan forest ini terakhir kali bergerak. Diturunkan, bukan kolom baru:
     * checkpoint terbaru kalau ada, kalau belum ada checkpoint sama sekali maka
     * event terakhir yang masuk — node yang rajin menerima event tapi belum
     * pernah dicheckpoint tetap tak boleh dilaporkan "tak pernah sinkron".
     */
    public function lastMeshSyncAt(): ?int
    {
        $checkpoint = LicenseCheckpointRecord::query()->max('generated_at');

        if ($checkpoint !== null) {
            return (int) $checkpoint;
        }

        // `max()` mengembalikan nilai mentah kolom (string datetime di SQLite),
        // bukan Carbon — jadi dikonversi eksplisit, bukan lewat ->timestamp.
        $latestEvent = max(
            $this->toTimestamp(StoredIssuerEvent::query()->max('updated_at')),
            $this->toTimestamp(StoredAuthorityEvent::query()->max('updated_at')),
        );

        return $latestEvent > 0 ? $latestEvent : null;
    }

    private function toTimestamp(mixed $value): int
    {
        if ($value === null) {
            return 0;
        }

        return is_numeric($value) ? (int) $value : (int) (strtotime((string) $value) ?: 0);
    }
}
