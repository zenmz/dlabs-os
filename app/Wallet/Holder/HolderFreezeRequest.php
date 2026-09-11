<?php

namespace App\Wallet\Holder;

use App\Wallet\DomainSeparation;
use App\Wallet\SignedStruct;

/**
 * Freeze self-service — "membekukan kartu" sementara, bukan menyerahkan kendali
 * seperti recovery penuh (32-wallet-mechanism.md §Self-service freeze).
 *
 * **Tiga jalur trigger, sengaja tidak cuma `spend_key`:**
 * - `spend_key` — kondisi normal, device masih dipercaya;
 * - `recovery_key` — dipakai saat `spend_key` **dicurigai** kompromi; jalur ini
 *   sengaja tidak bergantung pada kunci yang dicurigai bocor, karena kalau
 *   bergantung, ia tak berguna persis saat paling dibutuhkan;
 * - **guardian ack tunggal** (bukan quorum penuh) — saat holder tak bisa
 *   dihubungi tapi guardian curiga.
 *
 * Jalur guardian **hanya sah kalau account punya `HolderNoticeChannel`
 * terdaftar** ({@see self::guardianPathAllowed()}). Tanpa syarat itu, kewajiban
 * "beri tahu holder" bersandar pada objek yang boleh tak eksis — artinya
 * seseorang bisa membekukan wallet orang lain tanpa jalur apa pun untuk
 * memberitahunya.
 */
final readonly class HolderFreezeRequest extends SignedStruct
{
    public const string BY_SPEND_KEY = 'holder_spend_key';

    public const string BY_RECOVERY_KEY = 'holder_recovery_key';

    public const string BY_GUARDIAN = 'guardian';

    public function __construct(
        public string $requestId,
        public string $accountId,
        public string $initiatedBy,
        public int $requestedAt,
        public ?string $guardianMemberId = null,
        public ?string $reason = null,
        public int $schemaVersion = DomainSeparation::SCHEMA_VERSION,
    ) {}

    public function objectType(): string
    {
        return DomainSeparation::OBJECT_HOLDER_FREEZE_REQUEST;
    }

    public function payload(): array
    {
        return [
            'schema_version' => $this->schemaVersion,
            'request_id' => $this->requestId,
            'account_id' => $this->accountId,
            'initiated_by' => $this->initiatedBy,
            // Ter-atribusi: siapa guardian yang membekukan tercatat di directory.
            // Tidak menghilangkan griefing (guardian yang salah duga bisa freeze
            // berulang tiap kali holder unfreeze), tapi membuatnya terlihat —
            // dan itu batas mekanisme yang diakui, bukan lubang yang terlewat.
            'guardian_member_id' => $this->guardianMemberId,
            'reason' => $this->reason,
            'requested_at' => $this->requestedAt,
        ];
    }

    public function guardianPathAllowed(bool $noticeChannelRegistered): bool
    {
        if ($this->initiatedBy !== self::BY_GUARDIAN) {
            return true;
        }

        return $noticeChannelRegistered && $this->guardianMemberId !== null;
    }
}
