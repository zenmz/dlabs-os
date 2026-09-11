<?php

namespace App\Wallet\Cert;

use App\Wallet\DomainSeparation;
use App\Wallet\SignedStruct;

/**
 * Permintaan bergabung ke pool (10-identity-and-trust-net.md §Membentuk member).
 *
 * Ditandatangani **kunci identitas calon member sendiri** sebagai
 * proof-of-possession: tanpa itu siapa pun bisa mendaftarkan orang lain atas
 * pubkey yang memang publik, lalu memanen endorsement untuk identitas yang
 * bukan miliknya.
 *
 * `contactEndpointIds` bukan hiasan profil. Gerbang trust kernel menolak event
 * feed dari peer yang bukan kontak, jadi endpoint di sini adalah **yang harus
 * benar-benar dijadikan kontak** oleh issuer dan sesama member saat cert
 * terbit. Melewatkan langkah itu membuat member baru tak pernah menerima satu
 * pun event directory, dan gejalanya diam total — bukan error.
 */
final readonly class MembershipRequest extends SignedStruct
{
    /** @param  list<string>  $contactEndpointIds */
    public function __construct(
        public string $requestId,
        public string $poolId,
        public string $displayName,
        public string $memberIdentityPubkey,
        public ?string $profilePhotoHash,
        public array $contactEndpointIds,
        public int $createdAt,
        public int $schemaVersion = DomainSeparation::SCHEMA_VERSION,
    ) {}

    public function objectType(): string
    {
        return DomainSeparation::OBJECT_MEMBERSHIP_REQUEST;
    }

    public function payload(): array
    {
        return [
            'schema_version' => $this->schemaVersion,
            'request_id' => $this->requestId,
            'pool_id' => $this->poolId,
            'display_name' => $this->displayName,
            'member_identity_pubkey' => $this->memberIdentityPubkey,
            'profile_photo_hash' => $this->profilePhotoHash,
            'contact_endpoint_ids' => $this->contactEndpointIds,
            'created_at' => $this->createdAt,
        ];
    }

    /**
     * Hash yang di-endorse introducer. Sengaja `content_hash` permintaan, bukan
     * `request_id`: endorsement atas sebuah ID bisa dipindahkan ke permintaan
     * lain yang ber-ID sama tapi isinya berbeda (nama lain, pubkey lain), dan
     * introducer-nya tak akan pernah tahu ia menjamin orang yang berbeda.
     */
    public function endorsableHash(): string
    {
        return $this->contentHash();
    }
}
