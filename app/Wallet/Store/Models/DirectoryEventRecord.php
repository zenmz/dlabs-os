<?php

namespace App\Wallet\Store\Models;

use Illuminate\Database\Eloquent\Model;

/**
 * Histori TrustDirectory — append-only (invariant #8: data directory tidak
 * pernah dihapus). Tak ada `deleted_at` dan tak ada method hapus di sini
 * dengan sengaja: jalur yang tidak ada tidak bisa dipakai tanpa sadar.
 */
class DirectoryEventRecord extends Model
{
    public const string TYPE_BINDING_ISSUED = 'binding_issued';

    public const string TYPE_BINDING_RETIRED = 'binding_retired';

    public const string TYPE_ACCOUNT_OPENED = 'account_opened';

    public const string TYPE_KEY_ROTATED = 'key_rotated';

    public const string TYPE_FREEZE_APPLIED = 'freeze_applied';

    public const string TYPE_FREEZE_LIFTED = 'freeze_lifted';

    protected $table = 'dwallet_directory_events';

    public $timestamps = false;

    protected $fillable = ['event_type', 'account_id', 'subject_ref', 'payload', 'signature', 'recorded_at'];

    protected function casts(): array
    {
        return ['payload' => 'array', 'recorded_at' => 'integer'];
    }
}
