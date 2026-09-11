<?php

namespace App\Wallet\Store\Views;

use App\Wallet\Ledger\Validation\IntentRegistry;
use App\Wallet\Ledger\Validation\SignedIntent;

/**
 * Registry intent milik node yang **belum punya jalur penerimaan intent**.
 *
 * Jalur itu lahir di F5 (`TransactionIntent` holder → issuer lewat mailbox).
 * Sampai saat itu, jawaban jujur untuk setiap `resolve()` adalah "aku tak
 * pernah menerimanya" — dan konsekuensinya benar, bukan sekadar aman: block
 * yang memuat debit akan ditolak aturan #5 di node ini. Replika yang tak pernah
 * melihat intent-nya memang TIDAK boleh menerima debit; menganggapnya sah
 * karena issuer-nya bilang begitu adalah persis yang aturan #5 ada untuk
 * mencegah.
 *
 * Kelas ini sengaja bukan `null` yang di-skip di validator: nama yang muncul di
 * konstruktor lebih sulit terlupakan daripada cabang `if` yang hilang.
 */
final class UnreceivedIntentRegistry implements IntentRegistry
{
    public function resolve(string $intentId): ?SignedIntent
    {
        return null;
    }
}
