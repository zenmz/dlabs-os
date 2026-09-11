<?php

namespace DLabs\DMarketLicensingKit\Console\Commands\Concerns;

use App\Licensing\DomainSeparation;
use DLabs\DMarketLicensingKit\KeyVault\EnvelopeDecryptionException;
use DLabs\DMarketLicensingKit\KeyVault\FailedAttemptTracker;
use DLabs\DMarketLicensingKit\KeyVault\HotKeyVault;
use DLabs\DMarketLicensingKit\KeyVault\MachineId\MachineIdResolver;
use DLabs\DMarketLicensingKit\KeyVault\Support\CertVaultRole;
use DLabs\DMarketLicensingKit\KeyVault\Support\KeyVaultPaths;
use DLabs\DMarketLicensingKit\KeyVault\Support\LocalCertOwnership;
use DLabs\DMarketLicensingKit\KeyVault\UnlockedKey;
use RuntimeException;

/** Prompt passphrase + unlock role key — dipakai semua command license:* / governance:* generik. */
trait UnlocksKey
{
    /**
     * Unlock key PEMEGANG CERT (operational-signer/reseller/release-signer).
     *
     * Ada karena default lama `--role=operational-admin` menunjuk envelope datar
     * `keys/operational-admin.envelope.json` — lokasi yang TIDAK PERNAH dibuat
     * jalur UI. Sejak penerbitan cert pindah ke antrean Ops, key nyata hidup
     * per-cert di `keys/operational-signer/{cert_id}.envelope.json`
     * (`CertVaultRole`), jadi seluruh CLI penandatanganan gagal di instalasi
     * nyata — dengan saran `key:issue` yang justru menyesatkan (command itu
     * menolak role bernested, dan key baru tak berelasi dengan cert mana pun).
     *
     * `$role` yang diisi operator tetap dihormati apa adanya: kompatibilitas
     * untuk instalasi lama sekaligus escape hatch kalau envelope ada di tempat
     * tak lazim. Label role tak ikut menentukan keberhasilan buka — AAD dibaca
     * dari file envelope, bukan dari argumen ini (lihat `EnvelopeCodec::open()`).
     *
     * @throws RuntimeException kalau lokasi tak bisa ditentukan/envelope tak ada/passphrase salah
     */
    protected function unlockSigningKey(?string $role, ?string $certId, string $certType, int $now): UnlockedKey
    {
        if ($role !== null && $role !== '') {
            return $this->unlockRoleKey($role, $now);
        }

        if ($certId === null || $certId === '') {
            $this->error($this->certKeyHint($certType));
            throw new RuntimeException('Lokasi key tak bisa ditentukan — --cert-id maupun --role kosong.');
        }

        return $this->unlockRoleKey(CertVaultRole::path($certType, $certId), $now, CertVaultRole::envelopeRole($certType));
    }

    /**
     * @param  string  $role  path relatif envelope di bawah storage/licensing/keys/
     * @param  string|null  $envelopeRole  label role envelope kalau berbeda dari path (jalur per-cert)
     *
     * @throws RuntimeException kalau envelope tak ada/passphrase salah (sudah dicetak via $this->error() sebelum throw).
     */
    protected function unlockRoleKey(string $role, int $now, ?string $envelopeRole = null): UnlockedKey
    {
        $vault = new HotKeyVault(
            $envelopeRole ?? $role, DomainSeparation::NETWORK_ID, KeyVaultPaths::envelope($role),
            MachineIdResolver::detect(), new FailedAttemptTracker(KeyVaultPaths::attempts($role)),
        );

        if (! $vault->exists()) {
            $this->error("Envelope \"{$role}\" tidak ditemukan.");
            $this->line($this->missingEnvelopeHint($role));
            throw new RuntimeException("Envelope role \"{$role}\" tidak ditemukan.");
        }

        $passphrase = $this->secret("Passphrase key \"{$role}\"");

        // Mode non-interaktif (--no-interaction / pipe tanpa TTY): tak ada
        // jawaban, dan meneruskan null ke unlock() cuma menghasilkan TypeError
        // yang menyamarkan sebabnya. Passphrase memang TIDAK boleh lewat opsi
        // CLI (bocor ke history/ps), jadi jalur ini berakhir di sini.
        if ($passphrase === null || $passphrase === '') {
            $this->error('Passphrase kosong — command ini butuh sesi interaktif (passphrase sengaja tak bisa dilewatkan sbg opsi).');
            throw new RuntimeException('Passphrase kosong.');
        }

        try {
            return $vault->unlock($passphrase, $now);
        } catch (EnvelopeDecryptionException $e) {
            $this->error($e->getMessage());
            throw $e;
        }
    }

    /** Petunjuk saat operator tak menyebut --cert-id maupun --role: cert mana yang key-nya ADA di mesin ini. */
    private function certKeyHint(string $certType): string
    {
        $dir = CertVaultRole::dir($certType);
        $owned = LocalCertOwnership::certIdsFor($dir);

        if ($owned === []) {
            return "Tak ada key {$dir} di mesin ini — terbitkan cert lewat plugin DMarket Ops dulu "
                .'(key-nya dibuat di sana), atau sebutkan --role kalau envelope ada di lokasi lain.';
        }

        return '--cert-id wajib diisi. Key yang dipegang mesin ini: '.implode(', ', $owned)
            .". Contoh: --cert-id={$owned[0]}";
    }

    /** Envelope tak ada di path yang diminta — jangan asal menyuruh key:issue, tunjukkan yang benar-benar ada. */
    private function missingEnvelopeHint(string $role): string
    {
        $dir = str_contains($role, '/') ? explode('/', $role)[0] : null;

        if ($dir !== null) {
            $owned = LocalCertOwnership::certIdsFor($dir);

            return $owned === []
                ? "Direktori vault \"{$dir}\" kosong — key cert dibuat lewat plugin DMarket Ops, bukan key:issue."
                : "Key {$dir} yang ada di mesin ini: ".implode(', ', $owned).'.';
        }

        return "Role datar (buyer/merchant/reseller/...) dibuat dengan `key:issue {$role}`. "
            .'Untuk key pemegang cert, pakai --cert-id (envelope-nya per-cert, dibuat lewat plugin DMarket Ops).';
    }
}
