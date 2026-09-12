<?php

namespace App\Plugins\DMarket\Package;

use App\Licensing\Canonical;
use App\Licensing\DomainSeparation;
use App\Models\Setting;
use App\Services\P2pService;
use Throwable;

/**
 * Iklan ketersediaan byte artifact antar peer (40-package-delivery.md §"Mirror dan
 * availability"). Isinya SENGAJA cuma `(artifact_hash, size)` — bukan siapa membeli
 * apa, bukan produk apa yang dipasang seseorang.
 *
 * Memakai doc CRDT generik (`docPut`/`docEntries`), BUKAN feed tervalidasi seperti
 * katalog/lisensi. Larangan "raw DocStore untuk data authoritative"
 * (05-design-invariants.md §3) tidak berlaku di sini justru karena ketersediaan byte
 * bukan data otoritatif: peer boleh berbohong mengaku punya, dan paling buruk yang
 * terjadi adalah satu percobaan tarik yang gagal. Byte tetap untrusted sampai
 * `ArtifactVerifier` lolos, jadi mirror tak pernah berada di trust boundary.
 *
 * Opt-in: node hanya mengiklankan artifact yang benar-benar ia simpan.
 */
final class MirrorDirectory
{
    private const SETTING_KEY = 'dmarket_mirror_enabled';

    public function __construct(private readonly P2pService $p2p) {}

    public static function topic(): string
    {
        return Canonical::sha256Hex('dlabsos-dmarket-mirror-v1:'.DomainSeparation::NETWORK_ID);
    }

    public function isEnabled(): bool
    {
        return (bool) (Setting::query()->where('key', self::SETTING_KEY)->value('value')['enabled'] ?? false);
    }

    public function setEnabled(bool $enabled): void
    {
        Setting::updateOrCreate(['key' => self::SETTING_KEY], ['value' => ['enabled' => $enabled]]);
    }

    /**
     * Umumkan bahwa node ini punya byte `$artifactHash`. Best-effort: kegagalan
     * daemon tak boleh menggagalkan alur pemanggil (mengiklankan mirror itu
     * layanan sukarela, bukan bagian dari kebenaran apa pun).
     */
    public function advertise(string $artifactHash, int $size): void
    {
        if (! $this->isEnabled()) {
            return;
        }

        try {
            $peer = $this->p2p->endpointId();
            if ($peer === '') {
                return;
            }

            // Mengiklankan = berjanji ke peer lain bahwa kita melayani byte ini. Janji tanpa
            // kekebalan sapu berarti peer yang menariknya nanti mendarat di 404 — jadi pin
            // dulu, baru umumkan. (Menutupi `package:mirror` sekalian, yang cuma memanggil
            // ini berulang untuk seluruh release ber-byte.)
            $this->p2p->blobPin($artifactHash);

            // Kunci WAJIB memuat endpoint penulis. Doc kernel itu LWW map datar
            // (daemons/p2p/src/doc.rs) — kunci yang sama dari dua peer akan saling
            // menimpa, jadi `artifact:{hash}` polos justru menghapus mirror lain
            // alih-alih menambah satu.
            $this->p2p->docPut(self::topic(), self::keyFor($artifactHash, $peer), [
                'artifact_hash' => $artifactHash,
                'size' => $size,
                'peer' => $peer,
            ]);
        } catch (Throwable) {
            // diam — mirror tak wajib; ketersediaan bukan jaminan.
        }
    }

    public static function keyFor(string $artifactHash, string $peer): string
    {
        return "artifact:{$artifactHash}:{$peer}";
    }

    private function selfEndpointId(): string
    {
        try {
            return $this->p2p->endpointId();
        } catch (Throwable) {
            return '';
        }
    }

    /**
     * Endpoint peer yang mengaku punya byte `$artifactHash`.
     *
     * @return string[] endpoint_id, urutan tak berarti (tak ada peringkat kepercayaan
     *                  di sini — semua kandidat sama-sama untrusted)
     */
    public function peersFor(string $artifactHash): array
    {
        try {
            $entries = $this->p2p->docEntries(self::topic());
        } catch (Throwable) {
            return [];
        }

        $prefix = "artifact:{$artifactHash}:";
        $self = $this->selfEndpointId();
        $peers = [];

        foreach ($entries as $key => $value) {
            if (! str_starts_with((string) $key, $prefix)) {
                continue;
            }

            // Endpoint diambil dari KUNCI, bukan dari isi value — value ditulis peer
            // itu sendiri dan boleh berbohong; kunci yang menentukan ke siapa kita
            // menarik. (Salah alamat pun tak berbahaya: byte diverifikasi hash.)
            $peer = substr((string) $key, strlen($prefix));

            if ($peer !== '' && $peer !== $self) {
                $peers[] = $peer;
            }
        }

        return array_values(array_unique($peers));
    }
}
