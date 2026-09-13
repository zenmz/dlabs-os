<?php

namespace App\Plugins\DChat\Models;

use Illuminate\Database\Eloquent\Model;

class PackageJob extends Model
{
    protected $table = 'dchat_package_jobs';

    public const DIRECTION_OUTBOUND = 'outbound';

    public const DIRECTION_INBOUND = 'inbound';

    /** Tawaran yang menunggu keputusan orang di node penerima. */
    public const STATE_OFFERED = 'offered';

    /** Penerima sudah menekan Pasang; pengirim belum mendorong byte. */
    public const STATE_ACCEPTED = 'accepted';

    /** Byte sudah didorong pengirim; penerima boleh memasang. */
    public const STATE_SENT = 'sent';

    public const STATE_INSTALLING = 'installing';

    public const STATE_DONE = 'done';

    public const STATE_FAILED = 'failed';

    public const STATE_DECLINED = 'declined';

    public const STATE_EXPIRED = 'expired';

    /** Tawaran yang tak diputuskan selama ini melepas artefaknya. */
    public const OFFER_TTL_DAYS = 7;

    protected $fillable = [
        'job_id',
        'direction',
        'peer_endpoint_id',
        'slug',
        'type',
        'name',
        'version',
        'artifact_sha256',
        'artifact_path',
        'size',
        'state',
        'reason',
        'offer_expires_at',
        'decided_at',
    ];

    protected function casts(): array
    {
        return [
            'offer_expires_at' => 'datetime',
            'decided_at' => 'datetime',
        ];
    }

    /** Keadaan yang tak akan bergerak lagi — dipakai memutuskan byte mana masih perlu dipin. */
    public function isSettled(): bool
    {
        return in_array($this->state, [
            self::STATE_DONE,
            self::STATE_FAILED,
            self::STATE_DECLINED,
            self::STATE_EXPIRED,
        ], true);
    }

    public function isOfferExpired(): bool
    {
        return $this->state === self::STATE_OFFERED
            && $this->offer_expires_at !== null
            && $this->offer_expires_at->isPast();
    }
}
