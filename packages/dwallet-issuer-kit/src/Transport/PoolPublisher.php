<?php

namespace DLabs\DWalletIssuerKit\Transport;

use App\Services\P2pService;
use App\Wallet\Ledger\PoolBlock;
use App\Wallet\Store\Models\DirectoryKeyEpochRecord;
use App\Wallet\Transport\DirectoryKeyEpoch;
use App\Wallet\Transport\DirectorySeal;
use App\Wallet\Transport\MemberKeyEnvelope;
use App\Wallet\Transport\WalletTopic;
use App\Wallet\Transport\WireCodec;
use RuntimeException;

/**
 * Sisi terbit: block ke feed ledger, event directory ke feed directory.
 *
 * **Selalu `feedPublish()`, tidak pernah `feedAppend()` telanjang.** Append
 * tanpa subscribe menyimpan event ke penyimpanan lokal dan SELESAI — node lain
 * tak pernah menerimanya, dan penerbitnya sendiri tak melayani sync balik.
 * Kelas bug itu sudah benar-benar terjadi di licensing (cert & katalog terbit
 * "sukses", pembeli tak pernah melihat apa pun) dan hanya tersingkap saat uji
 * dua node nyata. Tak ada alasan mengulanginya di sini.
 */
final class PoolPublisher
{
    public function __construct(
        private readonly P2pService $p2p,
        private readonly string $poolId,
        private readonly string $issuerId,
        private readonly string $issuerSeedHex,
    ) {}

    /**
     * @param  list<string>  $bootstrapPeers
     * @return array{event_id: string, rides_live_gossip: bool, bytes: int}
     */
    public function publishBlock(PoolBlock $block, string $issuerSignature, array $bootstrapPeers = []): array
    {
        $envelope = WireCodec::encodeBlock($block, $issuerSignature);

        $result = $this->p2p->feedPublish(
            WalletTopic::ledgerFeedId($this->poolId),
            WalletTopic::APP,
            $envelope,
            [],
            $bootstrapPeers,
        );

        return [
            'event_id' => (string) ($result['event_id'] ?? ''),
            // Dilaporkan, bukan disembunyikan: block yang tak muat frame siaran
            // tetap sampai lewat ALPN feed-sync, tapi antarannya bergantung pada
            // peer yang bisa didial — bukan pada siaran yang merambat sendiri.
            'rides_live_gossip' => WireCodec::ridesLiveGossip($envelope),
            'bytes' => WireCodec::byteSize($envelope),
        ];
    }

    /**
     * Terbitkan satu objek directory dalam keadaan TERSEGEL.
     *
     * @param  array<string, mixed>  $payload  payload struct yang ditandatangani
     * @param  list<string>  $bootstrapPeers
     */
    public function publishDirectory(
        string $objectType,
        array $payload,
        string $signature,
        int $effectiveSequence,
        array $bootstrapPeers = [],
    ): array {
        $epoch = $this->currentEpoch();

        $sealed = DirectorySeal::seal(
            [
                'payload' => $payload,
                'signature' => $signature,
                'effective_sequence' => $effectiveSequence,
            ],
            $epoch->epoch_key,
            WalletTopic::directoryFeedId($this->poolId),
            $epoch->epoch,
            $objectType,
        );

        return $this->p2p->feedPublish(
            WalletTopic::directoryFeedId($this->poolId),
            WalletTopic::APP,
            WireCodec::encodeDirectory($objectType, $sealed, $this->issuerId),
            [],
            $bootstrapPeers,
        );
    }

    /**
     * Buka epoch kunci baru untuk sekumpulan member, lalu terbitkan.
     *
     * Kunci epoch disimpan lokal TERBUKA di baris yang sama — penerbit harus
     * bisa menyegel event berikutnya, dan menyegel amplop untuk dirinya sendiri
     * lalu membukanya kembali cuma menambah satu jalur yang bisa gagal tanpa
     * menambah satu pun jaminan.
     *
     * @param  array<string, string>  $memberPubkeys  member_id → pubkey identitas Ed25519 hex
     * @param  list<string>  $bootstrapPeers
     */
    public function rotateDirectoryEpoch(array $memberPubkeys, int $epochNumber, int $now, array $bootstrapPeers = []): DirectoryKeyEpoch
    {
        $key = DirectorySeal::generateKeyHex();

        $envelopes = [];

        // Berkunci INDEKS BUTA, bukan `member_id`: daftar penerima ikut lewat
        // kabel apa adanya, dan daftar anggota pool adalah data directory
        // (invariant #8), bukan metadata bebas.
        foreach ($memberPubkeys as $pubkey) {
            $envelopes[DirectoryKeyEpoch::index($this->poolId, $epochNumber, $pubkey)] = MemberKeyEnvelope::sealFor($key, $pubkey);
        }

        $epoch = new DirectoryKeyEpoch(
            poolId: $this->poolId,
            epoch: $epochNumber,
            envelopes: $envelopes,
            createdAt: $now,
            issuerId: $this->issuerId,
        );

        $signature = $epoch->signWith($this->issuerSeedHex);

        DirectoryKeyEpochRecord::query()->updateOrCreate(
            ['pool_id' => $this->poolId, 'epoch' => $epochNumber],
            [
                'issuer_id' => $this->issuerId,
                'payload' => $epoch->payload(),
                'issuer_signature' => $signature,
                'epoch_key' => $key,
                'received_at' => $now,
            ],
        );

        $this->p2p->feedPublish(
            WalletTopic::directoryFeedId($this->poolId),
            WalletTopic::APP,
            WireCodec::encodeDirectoryKeyEpoch($epoch, $signature),
            [],
            $bootstrapPeers,
        );

        return $epoch;
    }

    private function currentEpoch(): DirectoryKeyEpochRecord
    {
        $epoch = DirectoryKeyEpochRecord::query()
            ->where('pool_id', $this->poolId)
            ->whereNotNull('epoch_key')
            ->orderByDesc('epoch')
            ->first();

        if ($epoch === null) {
            // Gagal keras, bukan menerbitkan tanpa segel: "sementara ini plain
            // dulu" adalah bagaimana payload directory bocor ke seluruh mesh,
            // dan tak ada yang akan mengingat untuk mengembalikannya.
            throw new RuntimeException(
                'belum ada epoch kunci directory untuk pool '.$this->poolId.
                ' — jalankan `wallet:epoch:rotate` sebelum menerbitkan event directory'
            );
        }

        return $epoch;
    }
}
