<?php

namespace App\Licensing\Runtime\Trial;

use Illuminate\Database\Eloquent\Model;

/**
 * Catatan masa coba lokal satu produk. Sengaja TIDAK menyimpan
 * `monotonic_elapsed_checkpoint` yang disebut dokumen desain: monotonic clock
 * PHP (`hrtime()`) hidup sepanjang satu proses request saja, jadi kolomnya
 * cuma akan berisi angka yang tak berarti antar-request. Deteksi jam mundur
 * di sini bersandar pada high-water mark `last_seen_wall_clock` — itu yang
 * benar-benar bisa ditegakkan model proses Laravel.
 */
class TrialRecord extends Model
{
    protected $table = 'license_trials';

    protected $primaryKey = 'product_id';

    protected $keyType = 'string';

    public $incrementing = false;

    protected $fillable = [
        'product_id', 'node_pubkey', 'started_at', 'expires_at',
        'last_seen_wall_clock', 'mac',
    ];

    protected $casts = [
        'started_at' => 'integer',
        'expires_at' => 'integer',
        'last_seen_wall_clock' => 'integer',
    ];
}
