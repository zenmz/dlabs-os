<?php

namespace App\Marketplace\Store\Models;

use Illuminate\Database\Eloquent\Model;

/**
 * Baris `dmarket_search_queries` — lihat migration-nya untuk alasan tiga tugas
 * tabel ini (anti-loop, gerbang jawaban, reverse-path).
 */
class SearchQueryRecord extends Model
{
    protected $table = 'dmarket_search_queries';

    protected $primaryKey = 'query_id';

    public $incrementing = false;

    protected $keyType = 'string';

    protected $guarded = [];

    /** Query yang node ini keluarkan sendiri — jawabannya disimpan, bukan diteruskan. */
    public function isMine(): bool
    {
        return $this->origin === null;
    }
}
