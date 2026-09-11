<?php

namespace App\Wallet\Transport;

use App\Wallet\Ledger\LedgerTransaction;
use App\Wallet\Ledger\PoolBlock;

/**
 * Bentuk byte yang lewat pipa `feed()`: amplop DWallet, dua arah.
 *
 * **Block dikirim header-signed + body terpisah**, dan itu pemakaian pertama
 * dari pemisahan yang lahir di F1a. Penerima wajib memanggil
 * {@see PoolBlock::bodyMatchesRoot()} sebelum memakai body — tanpa itu,
 * pemisahan header/body berhenti jadi fitur dan mulai jadi lubang: header sah
 * dari issuer sungguhan, isinya ditukar di tengah jalan.
 *
 * **Dua batas ukuran, keduanya angka kernel, bukan angka pilihan kita:**
 *
 * - {@see self::MAX_EVENT_BYTES} = `MAX_FEED_PAYLOAD` daemon (400 KB). Di atas
 *   ini `feed_append` menolak; kita menolak lebih dulu supaya alasannya bernama.
 * - {@see self::LIVE_GOSSIP_BYTES} = `GOSSIP_PAYLOAD_LIMIT` daemon. Event yang
 *   melewatinya TETAP sampai — kernel mendorongnya lewat ALPN feed-sync + colek
 *   sentinel — tapi tidak lagi lewat siaran langsung, jadi antarannya lebih
 *   lambat dan bergantung pada peer yang bisa didial. Penerbit memakai
 *   {@see self::ridesLiveGossip()} untuk memecah block sebelum itu terjadi.
 *
 * Batas kedua itu pernah jadi cacat kernel yang membunuh koneksi gossip ke
 * tetangga untuk SEMUA topic, permanen dan tanpa satu baris log
 * (`plugins/DChat/docs/20260815-06`). Kernelnya sudah diperbaiki; yang
 * ditambahkan di sini adalah agar DWallet tidak menggantungkan kesehatan
 * jaringannya pada perbaikan di lapisan lain.
 */
final class WireCodec
{
    public const string KIND_BLOCK = 'block';

    public const string KIND_DIRECTORY = 'directory';

    public const string KIND_DIRECTORY_KEY_EPOCH = 'directory-key-epoch';

    /** `daemons/p2p/src/feed.rs::MAX_FEED_PAYLOAD` — di atas ini kernel menolak append. */
    public const int MAX_EVENT_BYTES = 400 * 1024;

    /** `daemons/p2p/src/fabric.rs::GOSSIP_PAYLOAD_LIMIT` — di atas ini kernel pindah ke jalur ALPN. */
    public const int LIVE_GOSSIP_FRAME_BYTES = 4096 - 512;

    /**
     * Pengembangan byte payload kita menjadi byte frame gossip.
     *
     * `FeedEvent.payload` bertipe `Vec<u8>` dan disiarkan lewat `serde_json`,
     * yang menuliskannya sebagai ARRAY ANGKA (`[123,45,…]`) — 2 sampai 4
     * karakter per byte, bukan 1. Kelas kesalahan ini sudah pernah menggigit
     * di mailbox (`MAX_PAYLOAD_BYTES` mengiklankan 400 KB, kenyataannya jauh
     * lebih kecil di kabel). Diambil batas atasnya, bukan rata-ratanya:
     * salah-tebak ke bawah cuma membuat kita memecah block lebih rajin dari
     * perlunya.
     */
    public const int WIRE_EXPANSION_FACTOR = 4;

    /** Ruang untuk `app`/`feed_id`/`event_id`/`sender`/`signature`/`seq`/`refs` di frame yang sama. */
    public const int FRAME_OVERHEAD_BYTES = 512;

    /** @return array<string, mixed> */
    public static function encodeBlock(PoolBlock $block, string $issuerSignature): array
    {
        $envelope = [
            'kind' => self::KIND_BLOCK,
            'header' => $block->payload(),
            'body' => array_map(fn (LedgerTransaction $tx) => $tx->payload(), $block->transactions),
            'issuer_signature' => $issuerSignature,
        ];

        self::assertAppendable($envelope);

        return $envelope;
    }

    /** @param  array<string, mixed>  $envelope */
    public static function decodeBlock(array $envelope): DecodedBlock
    {
        if (($envelope['kind'] ?? null) !== self::KIND_BLOCK) {
            throw MalformedEnvelope::because('kind bukan '.self::KIND_BLOCK);
        }

        $header = $envelope['header'] ?? null;
        $body = $envelope['body'] ?? null;
        $signature = $envelope['issuer_signature'] ?? null;

        if (! is_array($header) || ! is_array($body) || ! is_string($signature)) {
            throw MalformedEnvelope::because('header/body/issuer_signature tak lengkap');
        }

        $transactions = [];
        foreach ($body as $i => $txPayload) {
            if (! is_array($txPayload)) {
                throw MalformedEnvelope::because("transaksi ke-{$i} bukan objek");
            }
            $transactions[] = LedgerTransaction::fromPayload($txPayload);
        }

        return new DecodedBlock(self::blockFromHeader($header, $transactions), $signature);
    }

    /**
     * @param  array{epoch: int, nonce: string, ciphertext: string}  $sealed
     * @return array<string, mixed>
     */
    public static function encodeDirectory(string $objectType, array $sealed, string $issuerId): array
    {
        // `object_type` sengaja ikut TERBUKA di amplop walau ia juga terkunci di
        // AAD segel: penerima harus tahu segel ini mau dibuka sebagai apa
        // SEBELUM membukanya, dan kalau ia berbohong, AAD-nya yang menolak.
        // Menyembunyikannya cuma membuat penerima harus menebak-nebak dengan
        // mencoba semua tipe, dan percobaan yang gagal tak bisa dibedakan dari
        // serangan.
        $envelope = [
            'kind' => self::KIND_DIRECTORY,
            'object_type' => $objectType,
            'issuer_id' => $issuerId,
            'sealed' => $sealed,
        ];

        self::assertAppendable($envelope);

        return $envelope;
    }

    /** @param  array<string, mixed>  $envelope */
    public static function decodeDirectory(array $envelope): SealedDirectoryEvent
    {
        if (($envelope['kind'] ?? null) !== self::KIND_DIRECTORY) {
            throw MalformedEnvelope::because('kind bukan '.self::KIND_DIRECTORY);
        }

        $objectType = $envelope['object_type'] ?? null;
        $issuerId = $envelope['issuer_id'] ?? null;
        $sealed = $envelope['sealed'] ?? null;

        if (! is_string($objectType) || ! is_string($issuerId) || ! is_array($sealed)) {
            throw MalformedEnvelope::because('object_type/issuer_id/sealed tak lengkap');
        }

        return new SealedDirectoryEvent($objectType, $issuerId, $sealed);
    }

    /** @return array<string, mixed> */
    public static function encodeDirectoryKeyEpoch(DirectoryKeyEpoch $epoch, string $issuerSignature): array
    {
        $envelope = [
            'kind' => self::KIND_DIRECTORY_KEY_EPOCH,
            'payload' => $epoch->payload(),
            'issuer_signature' => $issuerSignature,
        ];

        self::assertAppendable($envelope);

        return $envelope;
    }

    /**
     * @param  array<string, mixed>  $envelope
     * @return array{0: DirectoryKeyEpoch, 1: string}
     */
    public static function decodeDirectoryKeyEpoch(array $envelope): array
    {
        if (($envelope['kind'] ?? null) !== self::KIND_DIRECTORY_KEY_EPOCH) {
            throw MalformedEnvelope::because('kind bukan '.self::KIND_DIRECTORY_KEY_EPOCH);
        }

        $payload = $envelope['payload'] ?? null;
        $signature = $envelope['issuer_signature'] ?? null;

        if (! is_array($payload) || ! is_string($signature)) {
            throw MalformedEnvelope::because('payload/issuer_signature tak lengkap');
        }

        return [DirectoryKeyEpoch::fromPayload($payload), $signature];
    }

    /** @param  array<string, mixed>  $envelope */
    public static function byteSize(array $envelope): int
    {
        return strlen((string) json_encode($envelope));
    }

    /**
     * Perkiraan ukuran frame gossip untuk amplop ini, sudah termasuk
     * pengembangan `Vec<u8>` → array angka.
     *
     * @param  array<string, mixed>  $envelope
     */
    public static function gossipFrameEstimate(array $envelope): int
    {
        return self::byteSize($envelope) * self::WIRE_EXPANSION_FACTOR + self::FRAME_OVERHEAD_BYTES;
    }

    /**
     * Muat di satu frame siaran gossip — penerbit memakai ini untuk memutuskan
     * memecah block, bukan untuk menolaknya.
     *
     * **Kenyataan yang perlu diketahui sebelum mengandalkannya:** anggaran yang
     * tersisa setelah pengembangan tinggal ~770 byte JSON, sementara satu
     * `LedgerTransaction` saja sudah lebih besar dari itu. Jadi block DWallet
     * praktis SELALU melewati jalur ALPN feed-sync, dan siaran langsung hanya
     * mengangkut colekan sentinel yang memberi tahu tetangga bahwa ada sesuatu
     * untuk ditarik. Itu bukan kegagalan — itu jalur yang memang disediakan
     * kernel untuk payload besar — tapi ia mengubah asumsi latensi: antaran
     * bergantung pada peer yang bisa didial, bukan pada siaran yang merambat.
     *
     * @param  array<string, mixed>  $envelope
     */
    public static function ridesLiveGossip(array $envelope): bool
    {
        return self::gossipFrameEstimate($envelope) < self::LIVE_GOSSIP_FRAME_BYTES;
    }

    /** @param  array<string, mixed>  $envelope */
    public static function assertAppendable(array $envelope): void
    {
        $size = self::byteSize($envelope);

        if ($size >= self::MAX_EVENT_BYTES) {
            throw MalformedEnvelope::because(
                "ukuran amplop {$size} byte >= batas append kernel ".self::MAX_EVENT_BYTES.
                ' — pecah block (policy max_transactions_per_block), jangan andalkan kernel menerimanya'
            );
        }
    }

    /**
     * @param  array<string, mixed>  $header
     * @param  list<LedgerTransaction>  $transactions
     */
    private static function blockFromHeader(array $header, array $transactions): PoolBlock
    {
        foreach (['schema_version', 'issuer_id', 'asset_spec_id', 'ledger_epoch', 'sequence', 'created_at', 'trust_directory_checkpoint_ref', 'policy_bundle_hash', 'transactions_root'] as $field) {
            if (! array_key_exists($field, $header)) {
                throw MalformedEnvelope::because("header block tanpa field {$field}");
            }
        }

        // `transactions_root` diambil APA ADANYA dari header, tidak dihitung
        // ulang dari body: kalau ia dihitung ulang di sini, header dan body
        // otomatis selalu cocok dan `bodyMatchesRoot()` berubah jadi tautologi
        // yang selalu benar — persis pemeriksaan yang paling ingin kita punya.
        return new PoolBlock(
            issuerId: (string) $header['issuer_id'],
            assetSpecId: (string) $header['asset_spec_id'],
            ledgerEpoch: (int) $header['ledger_epoch'],
            sequence: (int) $header['sequence'],
            prevBlockHash: $header['prev_block_hash'] === null ? null : (string) $header['prev_block_hash'],
            createdAt: (int) $header['created_at'],
            trustDirectoryCheckpointRef: (string) $header['trust_directory_checkpoint_ref'],
            policyBundleHash: (string) $header['policy_bundle_hash'],
            transactionsRoot: (string) $header['transactions_root'],
            transactions: $transactions,
            schemaVersion: (int) $header['schema_version'],
        );
    }
}
