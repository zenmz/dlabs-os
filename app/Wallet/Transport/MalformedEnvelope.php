<?php

namespace App\Wallet\Transport;

use RuntimeException;

/**
 * Amplop wire tak berbentuk — field hilang, tipe salah, atau ukurannya di luar
 * batas yang bisa di-append kernel.
 *
 * Melempar, bukan mengembalikan struct setengah jadi dengan nilai default:
 * field yang "kebetulan kosong" pada objek yang menentukan kepemilikan logam
 * akan terbawa jauh dari tempat ia hilang, dan di ujung sana ia terlihat
 * seperti data yang sah.
 */
final class MalformedEnvelope extends RuntimeException
{
    public static function because(string $detail): self
    {
        return new self("amplop wire DWallet tak berbentuk: {$detail}");
    }
}
