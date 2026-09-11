<?php

namespace App\Wallet\Store\Models;

use Illuminate\Database\Eloquent\Model;

/**
 * Endorsement seorang introducer atas satu permintaan keanggotaan.
 *
 * `UNIQUE(request_id, introducer_member_id)` di DB, bukan pemeriksaan di kode:
 * "dua introducer" yang dipenuhi satu orang bertanda tangan dua kali adalah
 * bentuk Sybil termurah yang ada, dan ia lolos setiap pemeriksaan yang cuma
 * menghitung jumlah baris.
 */
class EndorsementRecord extends Model
{
    protected $table = 'dwallet_endorsements';

    protected $primaryKey = 'endorsement_id';

    protected $keyType = 'string';

    public $incrementing = false;

    public $timestamps = false;

    protected $fillable = [
        'endorsement_id', 'request_id', 'introducer_member_id', 'pool_id',
        'endorsed_at', 'payload', 'introducer_signature',
    ];

    protected function casts(): array
    {
        return ['payload' => 'array', 'endorsed_at' => 'integer'];
    }
}
