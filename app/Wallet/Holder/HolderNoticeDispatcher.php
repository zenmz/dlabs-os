<?php

namespace App\Wallet\Holder;

use App\Services\P2pService;
use App\Wallet\Store\Models\NoticeChannelRecord;
use App\Wallet\Transport\WalletTopic;
use Illuminate\Support\Facades\Log;
use InvalidArgumentException;
use Throwable;

/**
 * Mengirim notice ke kanal yang didaftarkan holder (utang audit A4, ditutup di
 * F3 karena di sinilah transport-nya lahir).
 *
 * Sebelum ini `HolderNoticeChannel::NOTIFIABLE_EVENTS` punya **nol pembaca**:
 * daftar "peristiwa yang wajib memicu notice" ada, lengkap dengan alasan tiap
 * entrinya, dan tak satu pun notice pernah terkirim. Daftar tanpa pembaca
 * membaca seperti jaminan padahal ia catatan niat — dan yang paling dirugikan
 * justru holder yang sedang mengalami peristiwa di daftar itu.
 *
 * **Dua daftar, sengaja dipisah.** {@see self::SOURCED_EVENTS} adalah peristiwa
 * yang PADA COMMIT INI punya pemanggil di jalur eksekusi; {@see self::PENDING_SOURCES}
 * adalah yang sumbernya memang belum lahir, beserta fasenya. Pemisahan itu yang
 * membuat `NoticeSourceGuardTest` bisa memerah dua arah: saat ada peristiwa
 * yang diam-diam kehilangan pemanggilnya, dan saat ada yang ditambahkan tanpa
 * dinyatakan.
 */
final class HolderNoticeDispatcher
{
    /** Peristiwa yang benar-benar dipicu kode hari ini. */
    public const array SOURCED_EVENTS = [
        'key_rotated',
        'freeze_request_processed',
        'app_unlock_lockout',
    ];

    /**
     * Peristiwa yang pemanggilnya tinggal di PAKET, bukan di inti — dipetakan ke slugnya.
     *
     * Inti 0-dependency ke paket (ADR-003), jadi pemanggil yang benar memang di sana:
     * lockout app unlock lahir di endpoint milik DWallet, bersama model yang menyimpan
     * percobaannya. Yang tak boleh adalah membiarkan itu tak dinyatakan — tanpa daftar
     * ini, instalasi tanpa paketnya membaca peristiwa bersumber yang tak punya pemanggil
     * dan tak bisa membedakannya dari pemanggil yang hilang diam-diam.
     */
    public const array PACKAGE_SOURCES = [
        'app_unlock_lockout' => 'dwallet',
    ];

    /** Peristiwa yang sumbernya belum ada, beserta fase yang melahirkannya. */
    public const array PENDING_SOURCES = [
        'transaction_hold_created' => 'F5 (TransactionHold lahir bersama jalur transfer)',
        'second_factor_requested' => 'F5 (challenge second factor dipicu saat commit transaksi)',
    ];

    public function __construct(private readonly P2pService $p2p) {}

    /**
     * @param  array<string, mixed>  $detail
     * @return int jumlah kanal yang benar-benar dikirimi
     */
    public function notify(string $accountId, string $event, array $detail, int $now): int
    {
        if (! in_array($event, HolderNoticeChannel::NOTIFIABLE_EVENTS, true)) {
            // Nama peristiwa yang salah ketik akan mengirim notice yang tak
            // pernah sampai ke daftar mana pun, dan diam. Lebih baik meledak di
            // pemanggilnya.
            throw new InvalidArgumentException("Peristiwa '{$event}' tidak ada di HolderNoticeChannel::NOTIFIABLE_EVENTS.");
        }

        $channels = NoticeChannelRecord::query()->where('account_id', $accountId)->get();

        if ($channels->isEmpty()) {
            // Bukan galat: kanal notice opt-in di v1. Tapi dicatat, supaya
            // "holder tak pernah diberi tahu" bisa dibedakan dari "notice
            // terkirim tapi tak dibaca".
            Log::info('dwallet: notice tanpa kanal terdaftar', ['account_id' => $accountId, 'event' => $event]);

            return 0;
        }

        $sent = 0;

        foreach ($channels as $channel) {
            // Hanya kanal ber-endpoint P2P yang punya transport di instalasi
            // ini. Email dan SMS terdaftar di kosakata `HolderNoticeChannel`,
            // tapi repo ini tak punya pengirimnya — dan mengaku "terkirim" untuk
            // kanal yang tak punya jalur adalah tepat kelas cacat yang sedang
            // ditutup A4. Dicatat sebagai kanal tanpa transport, tidak dihitung
            // terkirim.
            if ($channel->channel_type !== HolderNoticeChannel::TYPE_PUSH_SECOND_FACTOR) {
                Log::info('dwallet: kanal notice tanpa transport di instalasi ini', [
                    'account_id' => $accountId,
                    'event' => $event,
                    'channel_type' => $channel->channel_type,
                ]);

                continue;
            }

            try {
                $this->p2p->mailboxSend(
                    $channel->destination_ref,
                    WalletTopic::APP,
                    'holder-notice',
                    // Idempotensi mailbox berkunci `(app, id)`: id yang memuat
                    // account+peristiwa+waktu membuat kiriman ulang karena retry
                    // tak berubah jadi notice kedua di layar holder.
                    hash('sha256', $accountId.':'.$event.':'.$now.':'.$channel->channel_id),
                    ['event' => $event, 'account_id' => $accountId, 'at' => $now, 'detail' => $detail],
                );
                $sent++;
            } catch (Throwable $e) {
                // Notice yang gagal terkirim TIDAK menggagalkan operasi yang
                // memicunya: rotasi kunci yang sudah commit tidak boleh
                // di-rollback karena daemon P2P sedang mati. Yang dijaga adalah
                // kegagalannya terlihat.
                Log::warning('dwallet: notice gagal terkirim', [
                    'account_id' => $accountId,
                    'event' => $event,
                    'channel' => $channel->channel_id,
                    'error' => $e->getMessage(),
                ]);
            }
        }

        return $sent;
    }
}
