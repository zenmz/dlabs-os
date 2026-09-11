<?php

namespace App\Wallet\Store\Models;

use Illuminate\Database\Eloquent\Model;

/**
 * Baris TrustDirectory untuk seorang member — **append-only per perubahan
 * status**, bukan satu baris yang ditimpa.
 *
 * Bentuk ini yang membuat `membershipFor($memberId, $atSequence)` bisa menjawab
 * pertanyaan yang benar. Kalau statusnya ditimpa di tempat, satu-satunya
 * jawaban yang tersedia adalah "status sekarang", dan node yang memverifikasi
 * ulang chain lama akan menolak block yang dulu ia terima sendiri — melanggar
 * invariant #4 tanpa ada yang berbohong.
 */
class MembershipRecord extends Model
{
    protected $table = 'dwallet_memberships';

    public $timestamps = false;

    protected $fillable = [
        'member_id', 'pool_id', 'member_identity_pubkey', 'member_profile_hash',
        'endorsement_refs', 'status', 'valid_from', 'effective_sequence',
        'issuer_id', 'payload', 'issuer_signature', 'recorded_at', 'published_at',
    ];

    protected function casts(): array
    {
        return [
            'endorsement_refs' => 'array',
            'payload' => 'array',
            'valid_from' => 'integer',
            'effective_sequence' => 'integer',
            'recorded_at' => 'integer',
        ];
    }
}
