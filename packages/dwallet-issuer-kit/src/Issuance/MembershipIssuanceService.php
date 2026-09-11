<?php

namespace DLabs\DWalletIssuerKit\Issuance;

use App\Wallet\Cert\MemberEndorsement;
use App\Wallet\Cert\MembershipCert;
use App\Wallet\Cert\MembershipRequest;
use App\Wallet\Ledger\Validation\TrustDirectoryView;
use App\Wallet\Store\Models\EndorsementRecord;
use App\Wallet\Store\Models\MembershipRecord;
use Illuminate\Support\Facades\DB;

/**
 * Menerbitkan `MembershipCert` — gerbang masuk pool
 * (10-identity-and-trust-net.md §Membentuk member).
 *
 * Tiga hal yang diperiksa dan mudah tertukar:
 *
 * 1. **Proof-of-possession** calon member atas kunci identitasnya. Tanpa ini,
 *    siapa pun bisa mendaftarkan orang lain atas pubkey yang memang publik dan
 *    memanen endorsement untuk identitas yang bukan miliknya.
 * 2. **Endorsement menandatangani ISI permintaan** (`request_hash`), bukan
 *    `request_id`-nya. Kalau yang ditandatangani cuma ID, endorsement bisa
 *    dipindahkan ke permintaan lain ber-ID sama dengan nama dan pubkey yang
 *    berbeda — dan introducer-nya tak akan pernah tahu ia menjamin orang lain.
 * 3. **Introducer dinilai pada sequence-nya sendiri**, dan wajib `active` DI
 *    SANA. Endorsement adalah tindakan titik-waktu: introducer yang kemudian
 *    keluar tidak membatalkan cert yang telanjur terbit, tapi introducer yang
 *    SUDAH suspended saat menandatangani memang tak berhak menjamin siapa pun.
 *
 * **Batas gerbang ini, dinyatakan terang-terangan.** Yang ditegakkan adalah
 * yang dijanjikan dokumen: dua introducer aktif yang BERBEDA + persetujuan
 * issuer + histori endorsement yang transparan. Itu menaikkan ongkos Sybil,
 * bukan menutupnya — penyerang yang sudah punya dua member aktif sungguhan
 * tetap bisa memasukkan gelombang berikutnya. Dokumen sendiri menyatakan
 * sisanya urusan review pola endorsement (`15-threat-model.md`), dan
 * {@see EndorsementPatternReport} yang membuat pola itu bisa dilihat alih-alih
 * disimpulkan. Menegakkan aturan otomatis yang lebih keras di sini akan
 * menolak komunitas kecil yang sah — di mana memang cuma ada beberapa orang
 * yang saling menjamin.
 */
final class MembershipIssuanceService
{
    public function __construct(
        private readonly TrustDirectoryView $directory,
        private readonly string $poolId,
        private readonly string $issuerId,
        private readonly string $issuerSeedHex,
        private readonly int $minimumEndorsements = 2,
    ) {}

    /**
     * @param  list<array{endorsement: MemberEndorsement, signature: string}>  $endorsements
     *
     * @throws IssuanceRejected
     */
    public function issue(
        MembershipRequest $request,
        string $requestSignature,
        array $endorsements,
        string $memberId,
        int $atSequence,
        int $now,
    ): MembershipCert {
        if ($request->poolId !== $this->poolId) {
            throw IssuanceRejected::because(IssuanceRejected::POOL_MISMATCH, $request->poolId);
        }

        if (! $request->signatureValidFor($requestSignature, $request->memberIdentityPubkey)) {
            throw IssuanceRejected::because(IssuanceRejected::REQUEST_PROOF_INVALID, $request->requestId);
        }

        if (MembershipRecord::query()->where('member_id', $memberId)->exists()) {
            throw IssuanceRejected::because(IssuanceRejected::MEMBER_EXISTS, $memberId);
        }

        $accepted = $this->verifyEndorsements($request, $endorsements, $memberId, $atSequence);

        if (count($accepted) < $this->minimumEndorsements) {
            throw IssuanceRejected::because(
                IssuanceRejected::ENDORSEMENT_INSUFFICIENT,
                count($accepted).' introducer aktif yang berbeda, dari '.$this->minimumEndorsements.' yang dibutuhkan',
            );
        }

        $cert = new MembershipCert(
            memberId: $memberId,
            poolId: $this->poolId,
            memberIdentityPubkey: $request->memberIdentityPubkey,
            memberProfileHash: $request->contentHash(),
            endorsementRefs: array_values(array_map(
                fn (array $e) => $e['endorsement']->endorsementId,
                $accepted,
            )),
            validFrom: $now,
            status: MembershipCert::STATUS_ACTIVE,
            issuerId: $this->issuerId,
        );

        $signature = $cert->signWith($this->issuerSeedHex);

        DB::transaction(function () use ($cert, $signature, $accepted, $atSequence, $now) {
            MembershipRecord::query()->create([
                'member_id' => $cert->memberId,
                'pool_id' => $cert->poolId,
                'member_identity_pubkey' => $cert->memberIdentityPubkey,
                'member_profile_hash' => $cert->memberProfileHash,
                'endorsement_refs' => $cert->endorsementRefs,
                'status' => $cert->status,
                'valid_from' => $cert->validFrom,
                'effective_sequence' => $atSequence,
                'issuer_id' => $cert->issuerId,
                'payload' => $cert->payload(),
                'issuer_signature' => $signature,
                'recorded_at' => $now,
            ]);

            // Endorsement disimpan BERSAMA cert-nya, di transaksi yang sama:
            // `endorsement_refs` yang menunjuk baris yang tidak ada membuat
            // histori introducer — satu-satunya bahan review pola Sybil —
            // menjadi rantai putus yang tak bisa ditelusuri siapa pun.
            foreach ($accepted as $entry) {
                EndorsementRecord::query()->updateOrCreate(
                    ['endorsement_id' => $entry['endorsement']->endorsementId],
                    [
                        'request_id' => $entry['endorsement']->requestId,
                        'introducer_member_id' => $entry['endorsement']->introducerMemberId,
                        'pool_id' => $entry['endorsement']->poolId,
                        'endorsed_at' => $entry['endorsement']->endorsedAt,
                        'payload' => $entry['endorsement']->payload(),
                        'introducer_signature' => $entry['signature'],
                    ],
                );
            }
        });

        return $cert;
    }

    /**
     * Ubah status member (suspend/exit) — jalur yang menghentikan transaksi
     * baru di seluruh peer begitu event-nya menyebar.
     *
     * Menulis BARIS BARU, bukan menimpa: status lama tetap terbaca pada
     * sequence-nya sendiri, jadi block lama tetap dapat diverifikasi ulang
     * (invariant #4).
     */
    public function changeStatus(string $memberId, string $status, int $atSequence, int $now): MembershipCert
    {
        $current = $this->directory->membershipFor($memberId, $atSequence);

        if ($current === null) {
            throw IssuanceRejected::because(IssuanceRejected::MEMBER_NOT_ACTIVE, $memberId);
        }

        $cert = new MembershipCert(
            memberId: $current->memberId,
            poolId: $current->poolId,
            memberIdentityPubkey: $current->memberIdentityPubkey,
            memberProfileHash: $current->memberProfileHash,
            endorsementRefs: $current->endorsementRefs,
            validFrom: $now,
            status: $status,
            issuerId: $this->issuerId,
        );

        MembershipRecord::query()->create([
            'member_id' => $cert->memberId,
            'pool_id' => $cert->poolId,
            'member_identity_pubkey' => $cert->memberIdentityPubkey,
            'member_profile_hash' => $cert->memberProfileHash,
            'endorsement_refs' => $cert->endorsementRefs,
            'status' => $cert->status,
            'valid_from' => $cert->validFrom,
            'effective_sequence' => $atSequence,
            'issuer_id' => $cert->issuerId,
            'payload' => $cert->payload(),
            'issuer_signature' => $cert->signWith($this->issuerSeedHex),
            'recorded_at' => $now,
        ]);

        return $cert;
    }

    /**
     * @param  list<array{endorsement: MemberEndorsement, signature: string}>  $endorsements
     * @return list<array{endorsement: MemberEndorsement, signature: string}>
     */
    private function verifyEndorsements(MembershipRequest $request, array $endorsements, string $memberId, int $atSequence): array
    {
        $accepted = [];
        $seenIntroducers = [];

        foreach ($endorsements as $entry) {
            $endorsement = $entry['endorsement'];

            if (! hash_equals($request->endorsableHash(), $endorsement->requestHash)) {
                throw IssuanceRejected::because(
                    IssuanceRejected::ENDORSEMENT_WRONG_REQUEST,
                    "endorsement {$endorsement->endorsementId} menandatangani isi permintaan yang berbeda",
                );
            }

            if ($endorsement->poolId !== $this->poolId) {
                throw IssuanceRejected::because(IssuanceRejected::POOL_MISMATCH, $endorsement->endorsementId);
            }

            if ($endorsement->introducerMemberId === $memberId) {
                throw IssuanceRejected::because(IssuanceRejected::SELF_ENDORSEMENT, $memberId);
            }

            // Duplikat DITOLAK, bukan didiam-diamkan lalu dihitung sekali.
            // "Dua introducer" yang dipenuhi satu orang bertanda tangan dua kali
            // adalah percobaan yang harus terlihat, dan menelannya diam-diam
            // membuat penyerang cuma perlu mencoba lagi dengan cara lain.
            if (isset($seenIntroducers[$endorsement->introducerMemberId])) {
                throw IssuanceRejected::because(
                    IssuanceRejected::INTRODUCER_DUPLICATE,
                    $endorsement->introducerMemberId,
                );
            }

            $introducer = $this->directory->membershipFor($endorsement->introducerMemberId, $endorsement->introducerSequence);

            if ($introducer === null || ! $introducer->canTransact() || $endorsement->introducerSequence > $atSequence) {
                throw IssuanceRejected::because(
                    IssuanceRejected::INTRODUCER_NOT_ACTIVE,
                    "{$endorsement->introducerMemberId} pada sequence {$endorsement->introducerSequence}",
                );
            }

            if (! $endorsement->signatureValidFor($entry['signature'], $introducer->memberIdentityPubkey)) {
                throw IssuanceRejected::because(
                    IssuanceRejected::ENDORSEMENT_SIGNATURE_INVALID,
                    $endorsement->endorsementId,
                );
            }

            $seenIntroducers[$endorsement->introducerMemberId] = true;
            $accepted[] = $entry;
        }

        return $accepted;
    }
}
