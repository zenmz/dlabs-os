<?php

namespace App\Wallet\KeyVault;

/**
 * Dua envelope dengan **model ancaman berbeda** — pembedaan yang menentukan
 * apakah backup holder berguna sama sekali.
 *
 * `LocalAtRest` diikat ke mesin (`machine_id` ikut ke dalam derivasi wrapping
 * key, formula yang sama dengan hot key issuer di
 * `DLabs\DMarketLicensingKit\KeyVault\EnvelopeCodec`): file yang dicuri dari
 * device ini tak berguna di device lain.
 *
 * `RecoveryPackage` **tidak** diikat ke mesin, dan itu wajib. Paket backup ada
 * supaya bisa dibuka di device BERBEDA; mengikatnya ke mesin membuatnya tak bisa
 * dibuka persis pada satu-satunya keadaan ia dibutuhkan — saat device aslinya
 * hilang. Kegagalannya pun muncul paling telat: bukan saat backup dibuat,
 * melainkan berbulan-bulan kemudian saat restore, ketika sudah tak ada jalan
 * kembali. Kelas cacat ini sudah pernah menggigit di repo ini (container
 * di-recreate → machine-id baru → seluruh hot key machine-bound tak bisa
 * dibuka).
 *
 * Nilainya ikut ke dalam derivasi wrapping key, jadi passphrase yang sama
 * menghasilkan kunci berbeda untuk dua purpose — envelope lokal tidak bisa
 * dibuka sebagai recovery package maupun sebaliknya.
 */
enum BundlePurpose: string
{
    case LocalAtRest = 'local-at-rest';
    case RecoveryPackage = 'recovery-package';

    public function machineBound(): bool
    {
        return $this === self::LocalAtRest;
    }

    /**
     * Recovery package **tidak pernah** memuat spend key: restore memang
     * menerbitkan spend key baru lalu me-retire yang lama, jadi menyertakannya
     * cuma memperbesar akibat kalau paketnya bocor tanpa menambah satu pun
     * kemampuan.
     */
    public function carriesSpendKey(): bool
    {
        return $this === self::LocalAtRest;
    }
}
