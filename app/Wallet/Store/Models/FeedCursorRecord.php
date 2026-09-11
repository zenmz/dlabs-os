<?php

namespace App\Wallet\Store\Models;

use App\Wallet\Transport\FreshnessGate;
use Illuminate\Database\Eloquent\Model;

/**
 * Kapan node ini terakhir mendengar sesuatu di sebuah feed — bahan tunggal
 * {@see FreshnessGate}.
 *
 * Yang dicatat waktu MENDENGAR, bukan `created_at` block: pertanyaannya adalah
 * "apakah aku masih tersambung", bukan "seberapa baru block terakhir". Block
 * berumur seminggu yang baru tiba lewat catch-up menjawab pertanyaan pertama
 * dengan "ya".
 */
class FeedCursorRecord extends Model
{
    protected $table = 'dwallet_feed_cursors';

    protected $primaryKey = 'feed_id';

    protected $keyType = 'string';

    public $incrementing = false;

    public $timestamps = false;

    protected $fillable = ['feed_id', 'last_event_at', 'events_seen', 'last_checked_at'];

    protected function casts(): array
    {
        return ['last_event_at' => 'integer', 'events_seen' => 'integer', 'last_checked_at' => 'integer'];
    }
}
