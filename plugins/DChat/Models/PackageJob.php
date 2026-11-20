<?php

namespace App\Plugins\DChat\Models;

use Illuminate\Database\Eloquent\Model;

class PackageJob extends Model
{
    protected $table = 'dchat_package_jobs';

    public const DIRECTION_OUTBOUND = 'outbound';

    public const DIRECTION_INBOUND = 'inbound';

    /** Offer awaiting a human decision on the receiving node. */
    public const STATE_OFFERED = 'offered';

    /** Receiver pressed Install; sender has not pushed bytes yet. */
    public const STATE_ACCEPTED = 'accepted';

    /** Sender pushed the bytes; receiver may install. */
    public const STATE_SENT = 'sent';

    public const STATE_INSTALLING = 'installing';

    public const STATE_DONE = 'done';

    public const STATE_FAILED = 'failed';

    public const STATE_DECLINED = 'declined';

    public const STATE_EXPIRED = 'expired';

    /** Offers left undecided for this long release their artifact. */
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

    /** States that will not move again; used to decide which bytes still need pinning. */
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
