<?php

namespace App\Plugins\DMarket\Package;

use App\Services\P2pService;
use Throwable;

/**
 * Mengambil byte artifact untuk sebuah `PackageRelease` dari sumber mana pun yang
 * tersedia, lalu MEMVERIFIKASINYA sebelum dikembalikan
 * (40-package-delivery.md §"Delivery setelah approve" & §"Mirror dan availability").
 *
 * Prinsip yang menentukan bentuk kelas ini: **asal byte tak pernah jadi bahan
 * pertimbangan.** P2P dari penjual, mirror peer lain, atau file yang dicolok manual
 * lewat flashdisk — semuanya melewati `ArtifactVerifier` yang sama, jadi keputusan
 * akhirnya identik untuk bytes yang identik (gate G7b). Karena itu daftar sumber
 * boleh seagresif apa pun tanpa memperlebar permukaan kepercayaan.
 *
 * Yang TIDAK dilakukan di sini: memutuskan release mana yang harus diambil (itu
 * `PackageStore::installableReleases()`) dan memasang paketnya (itu
 * `PackageInstaller`). Kelas ini berhenti tepat setelah "byte asli sudah ada di
 * disk", sesuai batas yang dikunci: delivery berhenti di verified + tersimpan.
 */
final class ArtifactFetcher
{
    /** Label sumber "byte sudah ada di node ini" — dibaca `PackageDeliveryService`. */
    public const string SOURCE_LOCAL = 'lokal';

    /**
     * Batas satu tarikan artifact. Daemon memberi 30 detik PER OPERASI BACA
     * (`PULL_READ_TIMEOUT`) untuk berkas sampai 64 MB, sedangkan klien HTTP Laravel
     * default 30 detik untuk SELURUH request — artinya tanpa angka ini setiap
     * artifact yang butuh lebih dari setengah menit selalu mati di sisi kita dan
     * tercatat "tak terjangkau", padahal daemon boleh jadi menyelesaikan transfernya.
     */
    private const int PULL_TIMEOUT_SECONDS = 900;

    public function __construct(
        private readonly P2pService $p2p,
        private readonly ArtifactVerifier $verifier,
        private readonly MirrorDirectory $mirrors,
    ) {}

    /**
     * @param  string[]  $peers  kandidat endpoint tambahan (mis. penjual dari order),
     *                           dicoba SEBELUM mirror
     * @param  string|null  $localFile  path file yang disediakan operator (unduhan
     *                                  HTTPS/flashdisk) — dicoba paling dulu
     */
    public function fetch(PackageRelease $release, array $peers = [], ?string $localFile = null): ArtifactFetchResult
    {
        $platform = PackagePlatform::current();
        $kernelVersion = (string) config('workspace.kernel_version');
        $attempts = [];

        if ($localFile !== null) {
            $result = $this->verifier->verify($release, $localFile, $platform, $kernelVersion);
            if ($result->valid) {
                return ArtifactFetchResult::verified($localFile, "file:{$localFile}", $attempts);
            }

            // Byte manual yang tak lolos adalah kegagalan yang HARUS berhenti di sini:
            // operator menunjuk file spesifik, diam-diam menariknya dari jaringan
            // akan menyembunyikan fakta bahwa file yang ia percaya itu salah.
            return ArtifactFetchResult::failed("File yang diberikan tak lolos verifikasi: {$result->reason}", $attempts);
        }

        $localPath = $this->p2p->blobPath($release->artifactHash);

        if ($this->p2p->blobHas($release->artifactHash)) {
            $result = $this->verifier->verify($release, $localPath, $platform, $kernelVersion);
            if ($result->valid) {
                // SENGAJA tak memasang pin di cabang ini: byte sudah ada, artinya ia disematkan
                // saat mendarat (cabang di bawah / `ReleasePublishService`) atau akan disematkan
                // `p2p:blob-pins:sync` di boot berikutnya. Cabang ini justru dirancang tak
                // menyentuh apa pun, dan menambahkan satu round-trip daemon per fetch cuma untuk
                // memasang ulang pin yang sudah ada bukan pertukaran yang sepadan.
                return ArtifactFetchResult::verified($localPath, self::SOURCE_LOCAL, $attempts);
            }
            // Byte lokal ada tapi tak lolos — jangan hapus (kernel yang memilikinya),
            // tapi jangan pula dipercaya. Lanjut cari sumber lain.
            $attempts[] = "lokal: {$result->reason}";
        }

        $unreachable = false;

        foreach ($this->candidates($release->artifactHash, $peers) as $peer) {
            try {
                $pulled = $this->p2p->blobPull($peer, $release->artifactHash, self::PULL_TIMEOUT_SECONDS);
            } catch (Throwable $e) {
                $unreachable = true;
                // Peer tak terjangkau — beda dari "tak punya byte": ini layak dicoba
                // lagi nanti, jadi dicatat apa adanya untuk operator.
                $attempts[] = "{$peer}: tak terjangkau ({$e->getMessage()})";

                continue;
            }

            if (! $pulled) {
                $attempts[] = "{$peer}: tak punya byte ini";

                continue;
            }

            $result = $this->verifier->verify($release, $localPath, $platform, $kernelVersion);
            if ($result->valid) {
                $this->p2p->blobPin($release->artifactHash);
                // Node ini sekarang punya byte-nya → boleh ikut jadi mirror (opt-in,
                // hanya kalau operator menyalakannya).
                $this->mirrors->advertise($release->artifactHash, $release->artifactSize);

                return ArtifactFetchResult::verified($localPath, $peer, $attempts);
            }

            $attempts[] = "{$peer}: byte tiba tapi ditolak verifikasi ({$result->reason})";
        }

        return ArtifactFetchResult::failed(
            $attempts === []
                ? 'Tak ada sumber yang bisa dicoba (tak ada peer penjual maupun mirror yang dikenal).'
                : 'Semua sumber gagal.',
            $attempts,
            // Tak ada kandidat sama sekali juga layak diulang: peer penjual bisa
            // belum jadi kontak, mirror bisa muncul belakangan.
            unreachable: $unreachable || $attempts === [],
        );
    }

    /**
     * Peer eksplisit dulu (penjual yang memang berkewajiban menyimpan artifact yang
     * ia jual), baru mirror sukarela.
     *
     * @param  string[]  $peers
     * @return string[]
     */
    private function candidates(string $artifactHash, array $peers): array
    {
        return array_values(array_unique([...array_filter($peers), ...$this->mirrors->peersFor($artifactHash)]));
    }
}
