<?php

namespace App\Plugins\DMarketOps\Models;

use Illuminate\Database\Eloquent\Model;

/**
 * Antrean "signing request" cert (operational-signer, reseller,
 * release-signer) — sengaja dipisah dari
 * `JournalEntry`/`StoredAuthorityEvent` (record kripto ceremony, PK
 * natural/non-incrementing) karena ini murni tabel queue biasa. `request_id`
 * (UUID, kolom biasa bukan PK) dipakai lagi sebagai request_id ceremony saat
 * `issue()` supaya satu request bisa ditrace dari baris ini sampai
 * `license_approval_journal`.
 *
 * `source` ('local'|'p2p') adalah hook ekstensi P2P — v1 semua `local`
 * (diajukan lewat form di plugin ini sendiri ATAU lewat `SigningRequestQueue`
 * dari plugin pemilik key), nanti P2P mailbox listener tinggal insert row sama
 * dgn source='p2p' tanpa mengubah alur `issue()`.
 *
 * `cert_fields` = bag field spesifik tipe (hasil `CertFieldSpec::build()`),
 * bukan kolom per-field: tiap cert type punya himpunan field berbeda dan tabel
 * ini tak pernah difilter per field. Lihat migration 2026_08_11_000003.
 */
class SigningRequest extends Model
{
    protected $table = 'dmarket_ops_signing_requests';

    public const STATUS_PENDING = 'pending';

    public const STATUS_ISSUED = 'issued';

    public const STATUS_FAILED = 'failed';

    public const SOURCE_LOCAL = 'local';

    public const SOURCE_P2P = 'p2p';

    protected $fillable = [
        'request_id',
        'cert_type',
        'cert_id',
        'holder_pubkey',
        'product_scope',
        'cert_fields',
        'not_before',
        'not_after',
        'holder_label',
        'source',
        'status',
        'result',
        'error_message',
    ];

    protected $casts = [
        'product_scope' => 'array',
        'cert_fields' => 'array',
        'result' => 'array',
        'not_before' => 'integer',
        'not_after' => 'integer',
    ];
}
