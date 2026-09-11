<?php

namespace DLabs\DWalletIssuerKit\Store\Models;

use Illuminate\Database\Eloquent\Model;

/**
 * Baris write-ahead journal registrasi wallet — pola
 * `license_approval_journal` yang sudah terbukti.
 *
 * Urutannya yang menentukan, bukan keberadaan tabelnya: baris ditulis
 * **sebelum** apa pun ditandatangani, lalu ditandai `published` **sesudah**
 * seluruh penerbitan commit. Dengan urutan itu, proses yang mati di tengah
 * meninggalkan jejak `pending` yang bisa dilanjutkan; dengan urutan terbalik,
 * ia tidak meninggalkan apa-apa dan retry membuat account kedua.
 */
class RegistrationJournalEntry extends Model
{
    public const string STATUS_PENDING = 'pending';

    public const string STATUS_PUBLISHED = 'published';

    protected $table = 'dwallet_registration_journal';

    protected $primaryKey = 'request_id';

    protected $keyType = 'string';

    public $incrementing = false;

    protected $fillable = ['request_id', 'account_id', 'member_id', 'status', 'unsigned_payload', 'receipt', 'receipt_signature'];

    protected function casts(): array
    {
        return ['unsigned_payload' => 'array', 'receipt' => 'array'];
    }

    public function isPublished(): bool
    {
        return $this->status === self::STATUS_PUBLISHED;
    }
}
