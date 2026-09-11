<?php

namespace App\Licensing\Store\Models;

use Illuminate\Database\Eloquent\Model;

/** Snapshot periodik optimasi bootstrap/audit — BUKAN consensus root (22-license-replication-and-verification.md). */
class LicenseCheckpointRecord extends Model
{
    protected $table = 'license_checkpoints';

    protected $fillable = [
        'generated_at', 'authority_heads', 'issuer_heads',
        'merkle_root_of_events', 'signer_cert_id', 'signature',
    ];

    protected function casts(): array
    {
        return [
            'authority_heads' => 'array',
            'issuer_heads' => 'array',
        ];
    }
}
