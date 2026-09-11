<?php

namespace DLabs\DMarketLicensingKit\Issuance\Models;

use Illuminate\Database\Eloquent\Model;

/**
 * Baris write-ahead idempotency journal — `IssuanceJournal::remember()` insert
 * SEKALI per request_id sebelum sign, `markPublished()` menandai selesai
 * setelah broadcast berhasil. `unsigned_payload` = `{'event': array, 'payload'?: array}`
 * (event = field signed IssuerEvent/AuthorityEvent; payload = LicensePayload::toArray()
 * privat, HANYA ada untuk object_type=issuer-event — dibutuhkan supaya retry pasca-crash
 * bisa merekonstruksi LicensePayload yang PERSIS SAMA, bukan cuma event publiknya).
 */
class JournalEntry extends Model
{
    protected $table = 'license_approval_journal';

    protected $primaryKey = 'request_id';

    protected $keyType = 'string';

    public $incrementing = false;

    protected $fillable = [
        'request_id', 'object_type', 'action', 'unsigned_payload', 'event_hash', 'status', 'collected_signatures',
    ];

    protected function casts(): array
    {
        return [
            'unsigned_payload' => 'array',
            'collected_signatures' => 'array',
        ];
    }
}
