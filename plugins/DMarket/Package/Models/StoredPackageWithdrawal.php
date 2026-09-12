<?php

namespace App\Plugins\DMarket\Package\Models;

use App\Plugins\DMarket\Package\PackageWithdrawal;
use Illuminate\Database\Eloquent\Model;

/** Baris = satu `PackageWithdrawal` tervalidasi/quarantined, content-addressed. */
class StoredPackageWithdrawal extends Model
{
    public const string VERIFY_VALID = 'valid';

    public const string VERIFY_QUARANTINED = 'quarantined';

    protected $table = 'dmarket_package_withdrawals';

    protected $primaryKey = 'content_hash';

    protected $keyType = 'string';

    public $incrementing = false;

    protected $fillable = [
        'content_hash', 'schema_version', 'network_id', 'withdrawal_id', 'release_id',
        'reason_code', 'issued_at', 'release_signer_cert_id', 'signature',
        'verify_status', 'missing_refs',
    ];

    protected function casts(): array
    {
        return ['missing_refs' => 'array'];
    }

    public function toPackageWithdrawal(): PackageWithdrawal
    {
        return new PackageWithdrawal(
            networkId: $this->network_id,
            withdrawalId: $this->withdrawal_id,
            releaseId: $this->release_id,
            reasonCode: $this->reason_code,
            issuedAt: $this->issued_at,
            releaseSignerCertId: $this->release_signer_cert_id,
            signature: $this->signature,
            schemaVersion: $this->schema_version,
        );
    }

    public static function fromPackageWithdrawal(PackageWithdrawal $withdrawal, string $verifyStatus, ?array $missingRefs = null): self
    {
        return new self([
            'content_hash' => $withdrawal->contentHash(),
            'schema_version' => $withdrawal->schemaVersion,
            'network_id' => $withdrawal->networkId,
            'withdrawal_id' => $withdrawal->withdrawalId,
            'release_id' => $withdrawal->releaseId,
            'reason_code' => $withdrawal->reasonCode,
            'issued_at' => $withdrawal->issuedAt,
            'release_signer_cert_id' => $withdrawal->releaseSignerCertId,
            'signature' => $withdrawal->signature,
            'verify_status' => $verifyStatus,
            'missing_refs' => $missingRefs,
        ]);
    }
}
