<?php

namespace App\Wallet\KeyVault;

use DLabs\DMarketLicensingKit\KeyVault\MachineId\MachineIdAdapter;
use DLabs\DMarketLicensingKit\KeyVault\Support\AtomicFile;
use RuntimeException;
use SensitiveParameter;

/**
 * Siklus hidup bundle kunci holder di satu device: create → unlock → rotate,
 * plus export/import recovery package.
 *
 * Private key **hanya** ada sebagai {@see WalletKeyBundle} di memory proses yang
 * memanggil `unlock()`; tak pernah ditulis balik ke disk dalam bentuk plaintext,
 * dan tak pernah punya bentuk serialisasi yang bisa menyeberang
 * ({@see WalletKeyBundle::publicKeys()} satu-satunya yang boleh keluar).
 *
 * Tulisan ke disk lewat `AtomicFile` yang sudah ada (tmp + rename + 0600) —
 * proses yang mati di tengah write tak pernah meninggalkan envelope setengah
 * jadi, dan envelope setengah jadi di sini berarti kunci yang hilang selamanya.
 */
final class WalletKeyBundleVault
{
    public function __construct(
        private readonly string $bundlePath,
        private readonly MachineIdAdapter $machine,
    ) {}

    public function exists(): bool
    {
        return is_file($this->bundlePath);
    }

    public function create(#[SensitiveParameter] string $passphrase, int $now, bool $enrollRecoveryKey = true): WalletKeyBundle
    {
        if ($this->exists()) {
            throw new RuntimeException("Bundle sudah ada di {$this->bundlePath} — pakai unlock/rotate, bukan create ulang (create ulang = account lain).");
        }

        $bundle = WalletKeyBundle::generate($now, $enrollRecoveryKey);
        $this->write($bundle, $passphrase);

        return $bundle;
    }

    public function unlock(#[SensitiveParameter] string $passphrase): WalletKeyBundle
    {
        $json = AtomicFile::read($this->bundlePath);

        if ($json === null) {
            throw new RuntimeException("Tak ada bundle di {$this->bundlePath}.");
        }

        return BundleCodec::open(SealedBundle::fromJson($json), $passphrase, $this->machine);
    }

    /**
     * Rotasi spend key: `account_id` dan master key tidak berubah, `key_version`
     * naik. Yang berganti cuma kunci yang dipakai sehari-hari — itulah alasan
     * rotasi tidak membuat account baru.
     */
    public function rotateSpendKey(#[SensitiveParameter] string $passphrase): WalletKeyBundle
    {
        $rotated = $this->unlock($passphrase)->withNewSpendKey();
        $this->write($rotated, $passphrase);

        return $rotated;
    }

    /** Paket backup: tanpa machine binding, tanpa spend key. */
    public function exportRecoveryPackage(#[SensitiveParameter] string $passphrase, #[SensitiveParameter] string $packagePassphrase): string
    {
        return BundleCodec::seal(
            $this->unlock($passphrase),
            $packagePassphrase,
            BundlePurpose::RecoveryPackage,
        )->toJson();
    }

    /**
     * Import di device baru. Bundle yang masuk **tak punya spend key**, jadi
     * langkah wajib sesudahnya adalah menerbitkan yang baru
     * ({@see WalletKeyBundle::withNewSpendKey()}) lalu me-retire yang lama lewat
     * `key_rotate` — bukan memakai kembali key lama, yang justru mungkin sudah
     * berada di tangan orang lain bersama device yang hilang.
     */
    public function importRecoveryPackage(string $packageJson, #[SensitiveParameter] string $packagePassphrase, #[SensitiveParameter] string $newLocalPassphrase): WalletKeyBundle
    {
        $envelope = SealedBundle::fromJson($packageJson);

        if ($envelope->purpose !== BundlePurpose::RecoveryPackage) {
            throw new RuntimeException('Berkas ini bukan recovery package — envelope lokal terikat device asalnya dan tak dapat dipindah.');
        }

        $restored = BundleCodec::open($envelope, $packagePassphrase)->withNewSpendKey();
        $this->write($restored, $newLocalPassphrase);

        return $restored;
    }

    private function write(WalletKeyBundle $bundle, #[SensitiveParameter] string $passphrase): void
    {
        AtomicFile::write(
            $this->bundlePath,
            BundleCodec::seal($bundle, $passphrase, BundlePurpose::LocalAtRest, $this->machine)->toJson(),
        );
    }
}
