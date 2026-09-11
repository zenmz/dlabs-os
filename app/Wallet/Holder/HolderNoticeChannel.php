<?php

namespace App\Wallet\Holder;

use App\Wallet\DomainSeparation;
use App\Wallet\SignedStruct;

/**
 * Kanal notifikasi yang **independen dari Device A**
 * (12-wallet-creation.md §Kanal notifikasi independen).
 *
 * Second factor menutup celah malware *meminta* signature; kanal ini menjawab
 * kebutuhan yang berbeda — holder perlu **tahu saat** hal sensitif terjadi,
 * bukan cuma diminta menyetujui. Independen dari Device A karena Device A-lah
 * yang berpotensi kena malware; notice yang cuma muncul di sana bisa disembunyikan
 * oleh pihak yang justru ingin diberitahukan.
 *
 * `push_second_factor_device` adalah default terkuat: device itu sudah terbukti
 * terpisah. Email/SMS fallback untuk holder yang belum punya device kedua.
 *
 * **Residual risk yang diakui:** kanal ini opt-in di v1, jadi holder yang tak
 * pernah mendaftarkannya tidak menerima notice sama sekali. Konsekuensinya
 * ditegakkan di tempat lain: freeze sepihak guardian **ditolak** kalau kanal
 * tak terdaftar ({@see HolderFreezeRequest}) — kewajiban "beri tahu holder"
 * tidak boleh bersandar pada objek yang boleh tak eksis.
 */
final readonly class HolderNoticeChannel extends SignedStruct
{
    public const string TYPE_PUSH_SECOND_FACTOR = 'push_second_factor_device';

    public const string TYPE_EMAIL = 'email';

    public const string TYPE_SMS = 'sms';

    /** Peristiwa yang wajib memicu notice — daftar ini ikut diuji, bukan dokumentasi. */
    public const array NOTIFIABLE_EVENTS = [
        'transaction_hold_created',
        'second_factor_requested',
        'app_unlock_lockout',
        'freeze_request_processed',
        // `key_rotate`/binding versi baru WAJIB di sini: itu operasi paling kuat
        // (mengganti kendali spend key). Tanpanya, device-takeover lewat recovery
        // package yang dicuri berjalan senyap ke holder korban.
        'key_rotated',
    ];

    public function __construct(
        public string $channelId,
        public string $accountId,
        public string $channelType,
        public string $destinationRef,
        public int $registeredAt,
        public int $schemaVersion = DomainSeparation::SCHEMA_VERSION,
    ) {}

    public function objectType(): string
    {
        return DomainSeparation::OBJECT_HOLDER_NOTICE_CHANNEL;
    }

    public function payload(): array
    {
        return [
            'schema_version' => $this->schemaVersion,
            'channel_id' => $this->channelId,
            'account_id' => $this->accountId,
            'channel_type' => $this->channelType,
            'destination_ref' => $this->destinationRef,
            'registered_at' => $this->registeredAt,
        ];
    }
}
