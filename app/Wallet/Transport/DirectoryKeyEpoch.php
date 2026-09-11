<?php

namespace App\Wallet\Transport;

use App\Wallet\DomainSeparation;
use App\Wallet\SignedStruct;

/**
 * Satu epoch kunci directory: kunci simetris pool, dibagikan sebagai amplop
 * `crypto_box_seal` per member aktif ({@see MemberKeyEnvelope}), diterbitkan
 * issuer ke feed directory.
 *
 * **Kenapa kunci per epoch, bukan satu kunci pool selamanya.** Member yang
 * `exited` tidak diminta melupakan kunci yang pernah dipegangnya — permintaan
 * itu tak pernah bisa ditegakkan. Yang bisa ditegakkan: epoch berikutnya
 * memakai kunci baru yang amplopnya tidak lagi diterbitkan untuknya. Ia tetap
 * bisa membaca histori yang memang sudah pernah dilihatnya, dan berhenti pada
 * peristiwa sesudah kepergiannya.
 *
 * Struct ini SIGNED sekaligus membungkus rahasia, dan dua peran itu tidak
 * bercampur: signature issuer mengunci **daftar amplopnya** (jadi tak ada yang
 * bisa menyelipkan amplop untuk pubkey asing), sementara isi kuncinya sendiri
 * hanya terbuka bagi pemegang kunci identitas yang bersangkutan.
 */
final readonly class DirectoryKeyEpoch extends SignedStruct
{
    /** @param  array<string, string>  $envelopes  indeks buta → amplop base64 ({@see self::index()}) */
    public function __construct(
        public string $poolId,
        public int $epoch,
        public array $envelopes,
        public int $createdAt,
        public string $issuerId,
        public int $schemaVersion = DomainSeparation::SCHEMA_VERSION,
    ) {}

    public function objectType(): string
    {
        return DomainSeparation::OBJECT_DIRECTORY_KEY_EPOCH;
    }

    public function payload(): array
    {
        // `envelopes` di-ksort supaya urutan penerbitan tidak menggeser
        // `content_hash`: dua issuer yang menerbitkan daftar member yang sama
        // dalam urutan berbeda harus menghasilkan byte yang sama, kalau tidak
        // "block yang sama" jadi dua objek berbeda di mata verifier.
        $envelopes = $this->envelopes;
        ksort($envelopes);

        return [
            'schema_version' => $this->schemaVersion,
            'pool_id' => $this->poolId,
            'epoch' => $this->epoch,
            'envelopes' => $envelopes,
            'created_at' => $this->createdAt,
            'issuer_id' => $this->issuerId,
        ];
    }

    /**
     * Indeks amplop untuk seorang penerima — **bukan `member_id`-nya**.
     *
     * Isi event directory memang tersegel, tapi event epoch memuat daftar
     * penerima — kalau daftar itu berkunci `member_id` terbuka, siapa pun yang
     * menerima feed (termasuk peer di luar pool, yang byte-nya juga dipegang
     * kernel P2P) bisa membaca **daftar anggota pool** dari situ, tanpa perlu
     * membuka isi profil atau saldo. Itu tetap data directory, dan invariant #8
     * menyatakan data directory tidak perlu keluar dari pool.
     *
     * Indeksnya diturunkan dari pubkey identitas, jadi penerima bisa menghitung
     * miliknya sendiri tanpa bertanya siapa pun. Batas jujurnya: ini
     * **pembutaan, bukan penyembunyian** — pihak yang sudah tahu pubkey seorang
     * member dapat memeriksa apakah ia ada di epoch tertentu. Yang hilang adalah
     * daftar anggota yang bisa dibaca begitu saja dari kabel.
     */
    public static function index(string $poolId, int $epoch, string $memberIdentityPubkeyHex): string
    {
        return hash('sha256', 'dlabsos-dwallet-epoch-index-v1'."\0".$poolId."\0".$epoch."\0".$memberIdentityPubkeyHex);
    }

    /** Amplop untuk sebuah indeks, atau null kalau epoch ini bukan untuknya. */
    public function envelopeFor(string $index): ?string
    {
        return $this->envelopes[$index] ?? null;
    }

    /** @param  array<string, mixed>  $payload */
    public static function fromPayload(array $payload): self
    {
        return new self(
            poolId: (string) $payload['pool_id'],
            epoch: (int) $payload['epoch'],
            envelopes: array_map(strval(...), (array) $payload['envelopes']),
            createdAt: (int) $payload['created_at'],
            issuerId: (string) $payload['issuer_id'],
            schemaVersion: (int) $payload['schema_version'],
        );
    }
}
