<?php

namespace App\Wallet\Ledger;

use RuntimeException;

/**
 * Penolakan transaksi oleh state machine, **selalu dengan alasan bernama**.
 *
 * Kenapa bukan `return false`: test yang cuma memastikan "ditolak" terlalu
 * mudah lulus karena alasan yang salah — transaksi replay yang kebetulan
 * ditolak karena saldo kurang tetap hijau, sampai suatu hari saldonya cukup.
 * Dengan alasan bernama, test menuntut sebab yang spesifik, dan perubahan
 * perilaku yang tidak disengaja jadi kelihatan.
 */
final class RejectedTransaction extends RuntimeException
{
    public const string INTENT_REPLAY = 'intent_replay';

    public const string TX_REPLAY = 'tx_replay';

    public const string ACCOUNT_SEQ_GAP = 'account_seq_gap';

    public const string UNBALANCED = 'unbalanced';

    public const string UNKNOWN_ACCOUNT = 'unknown_account';

    public const string ACCOUNT_EXISTS = 'account_exists';

    public const string ACCOUNT_NOT_DEBITABLE = 'account_not_debitable';

    public const string INSUFFICIENT_AVAILABLE = 'insufficient_available';

    public const string INSUFFICIENT_LOCKED = 'insufficient_locked';

    public const string SUBJECT_MISMATCH = 'subject_mismatch';

    public const string BODY_ROOT_MISMATCH = 'body_root_mismatch';

    public const string BLOCK_SEQUENCE_GAP = 'block_sequence_gap';

    public function __construct(public readonly string $reason, string $detail = '')
    {
        parent::__construct(trim("Transaksi ditolak [{$reason}] {$detail}"));
    }

    public static function because(string $reason, string $detail = ''): self
    {
        return new self($reason, $detail);
    }
}
