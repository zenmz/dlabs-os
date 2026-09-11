<?php

namespace App\Wallet\Transport;

use RuntimeException;

/**
 * Amplop directory tidak dapat dibuka.
 *
 * Punya `reason` bernama, bukan sekadar `false`: "aku bukan anggota pool ini",
 * "kunci epoch-nya belum kuterima", dan "byte-nya rusak/diutak-atik" adalah
 * tiga keadaan yang berbeda konsekuensinya — yang pertama normal, yang kedua
 * sembuh sendiri lewat catch-up, yang ketiga adalah temuan. Menyamakan
 * ketiganya membuat serangan terlihat seperti keterlambatan jaringan.
 */
final class SealOpenFailed extends RuntimeException
{
    public const string REASON_NO_EPOCH_KEY = 'no_epoch_key';

    public const string REASON_NOT_A_MEMBER = 'not_a_member';

    public const string REASON_TAMPERED = 'tampered';

    public const string REASON_MALFORMED = 'malformed';

    public function __construct(public readonly string $reason, string $message)
    {
        parent::__construct($message);
    }

    public static function because(string $reason, string $detail): self
    {
        return new self($reason, "amplop directory tak dapat dibuka ({$reason}): {$detail}");
    }
}
