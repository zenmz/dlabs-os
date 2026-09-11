<?php

namespace DLabs\DWalletIssuerKit\Issuance;

use RuntimeException;

/**
 * Penolakan registrasi oleh issuer, **selalu dengan alasan bernama** — pola yang
 * sama dengan `App\Wallet\Ledger\RejectedTransaction`, dan alasannya sama: test
 * yang cuma menuntut "ditolak" bisa hijau karena sebab yang sama sekali lain.
 */
final class IssuanceRejected extends RuntimeException
{
    public const string MEMBER_NOT_ACTIVE = 'member_not_active';

    public const string ACCOUNT_ID_MISMATCH = 'account_id_mismatch';

    public const string MASTER_PROOF_INVALID = 'master_proof_invalid';

    public const string MEMBER_PROOF_INVALID = 'member_proof_invalid';

    public const string SPEND_KEY_IN_USE = 'spend_key_in_use';

    public const string NO_EXECUTABLE_RECOVERY_PATH = 'no_executable_recovery_path';

    public const string RECOVERY_POLICY_MISMATCH = 'recovery_policy_mismatch';

    public const string ENDORSEMENT_INSUFFICIENT = 'endorsement_insufficient';

    public const string ACCOUNT_EXISTS = 'account_exists';

    /* --- Jalur keanggotaan (F3) --- */

    public const string REQUEST_PROOF_INVALID = 'request_proof_invalid';

    public const string ENDORSEMENT_SIGNATURE_INVALID = 'endorsement_signature_invalid';

    public const string ENDORSEMENT_WRONG_REQUEST = 'endorsement_wrong_request';

    public const string INTRODUCER_NOT_ACTIVE = 'introducer_not_active';

    public const string INTRODUCER_DUPLICATE = 'introducer_duplicate';

    public const string SELF_ENDORSEMENT = 'self_endorsement';

    public const string POOL_MISMATCH = 'pool_mismatch';

    public const string MEMBER_EXISTS = 'member_exists';

    public const string RECEIPT_SIGNATURE_INVALID = 'receipt_signature_invalid';

    public function __construct(public readonly string $reason, string $detail = '')
    {
        parent::__construct(trim("Registrasi ditolak [{$reason}] {$detail}"));
    }

    public static function because(string $reason, string $detail = ''): self
    {
        return new self($reason, $detail);
    }
}
