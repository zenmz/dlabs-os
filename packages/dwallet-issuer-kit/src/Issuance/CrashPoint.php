<?php

namespace DLabs\DWalletIssuerKit\Issuance;

/**
 * Titik mati buatan di dalam penerbitan — **hanya aktif kalau variabel
 * lingkungan `DWALLET_CRASH_POINT` diisi**, dan variabel itu tak pernah diisi
 * di jalur produksi mana pun.
 *
 * Ada di kode produksi dengan sengaja, bukan di test: atomicity tidak bisa
 * dibuktikan dengan memanggil method dan berharap. Ia harus dibuktikan dengan
 * proses yang benar-benar **dibunuh SIGKILL** di tengah transaksi, dan proses
 * itu menjalankan kode yang sama dengan yang dipakai sungguhan. Titik mati yang
 * hidup di dalam test double cuma membuktikan test double-nya atomic.
 *
 * SIGKILL, bukan exception: exception masih menjalankan rollback yang rapi, dan
 * yang perlu diuji justru keadaan saat tidak ada yang sempat merapikan apa pun.
 */
final class CrashPoint
{
    public const string ENV_KEY = 'DWALLET_CRASH_POINT';

    public const string AFTER_JOURNAL = 'after_journal';

    public const string AFTER_BINDING = 'after_binding';

    public const string AFTER_ACCOUNT_OPEN = 'after_account_open';

    public static function reachIfArmed(string $point): void
    {
        if (getenv(self::ENV_KEY) !== $point) {
            return;
        }

        // Bunuh diri sekeras mungkin: tanpa destructor, tanpa shutdown handler,
        // tanpa commit yang tertinggal setengah jalan dirapikan runtime.
        posix_kill(posix_getpid(), SIGKILL);
    }
}
