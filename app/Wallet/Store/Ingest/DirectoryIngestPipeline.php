<?php

namespace App\Wallet\Store\Ingest;

use App\Support\Canonical;
use App\Wallet\Cert\MemberEndorsement;
use App\Wallet\Cert\MembershipCert;
use App\Wallet\Cert\WalletBindingCert;
use App\Wallet\DomainSeparation;
use App\Wallet\Store\Models\DirectoryEventRecord;
use App\Wallet\Store\Models\DirectoryKeyEpochRecord;
use App\Wallet\Store\Models\EndorsementRecord;
use App\Wallet\Store\Models\MembershipRecord;
use App\Wallet\Store\Models\QuarantinedEventRecord;
use App\Wallet\Store\Models\WalletBindingRecord;
use App\Wallet\Transport\DirectoryKeyEpoch;
use App\Wallet\Transport\DirectorySeal;
use App\Wallet\Transport\MalformedEnvelope;
use App\Wallet\Transport\MemberKeyEnvelope;
use App\Wallet\Transport\SealOpenFailed;
use App\Wallet\Transport\WalletTopic;
use App\Wallet\Transport\WireCodec;

/**
 * Jalur masuk event TrustDirectory — yang isinya tersegel.
 *
 * Tiga keadaan "tak bisa dibuka" yang sengaja dibedakan, karena
 * konsekuensinya berbeda dan menyamakannya membuat serangan terlihat seperti
 * keterlambatan:
 *
 * - **kunci epoch-nya belum tiba** → dikarantina; sembuh sendiri begitu event
 *   epoch menyusul (urutan kedatangan tak pernah dijamin di gossip);
 * - **epoch-nya bukan untuk kita** → disimpan sebagai kondisi yang TERLIHAT
 *   (`epoch_key` null), bukan diam. Node di luar pool memang berhak menerima
 *   byte-nya — yang tidak boleh adalah ia bisa membacanya;
 * - **segelnya tidak cocok** → temuan, bukan keterlambatan.
 */
final class DirectoryIngestPipeline
{
    public function __construct(
        private readonly string $poolId,
        private readonly string $issuerPubkey,
        private readonly ?string $memberId = null,
        private readonly ?string $memberIdentitySeed = null,
    ) {}

    /** @param  array<string, mixed>  $envelope */
    public function ingest(array $envelope, int $now): IngestResult
    {
        $kind = $envelope['kind'] ?? null;

        return match ($kind) {
            WireCodec::KIND_DIRECTORY_KEY_EPOCH => $this->ingestKeyEpoch($envelope, $now),
            WireCodec::KIND_DIRECTORY => $this->ingestSealed($envelope, $now),
            default => IngestResult::invalid('kind amplop directory tak dikenal: '.var_export($kind, true)),
        };
    }

    /** @param  array<string, mixed>  $envelope */
    private function ingestKeyEpoch(array $envelope, int $now): IngestResult
    {
        try {
            [$epoch, $signature] = WireCodec::decodeDirectoryKeyEpoch($envelope);
        } catch (MalformedEnvelope $e) {
            return IngestResult::invalid($e->getMessage());
        }

        $hash = $epoch->contentHash();

        if (! $epoch->signatureValidFor($signature, $this->issuerPubkey)) {
            return IngestResult::invalid('signature issuer tidak sah untuk epoch kunci directory', $hash);
        }

        if (DirectoryKeyEpochRecord::query()->where('pool_id', $epoch->poolId)->where('epoch', $epoch->epoch)->exists()) {
            return IngestResult::duplicate($hash);
        }

        $key = $this->openEpochKey($epoch);

        DirectoryKeyEpochRecord::query()->create([
            'pool_id' => $epoch->poolId,
            'epoch' => $epoch->epoch,
            'issuer_id' => $epoch->issuerId,
            'payload' => $epoch->payload(),
            'issuer_signature' => $signature,
            'epoch_key' => $key,
            'received_at' => $now,
        ]);

        return IngestResult::valid($hash);
    }

    /**
     * Kunci epoch untuk node ini, atau null kalau epoch ini bukan untuknya.
     *
     * Baris ini yang membedakan "anggota pool" dari "peer yang menerima byte":
     * keduanya menyimpan event yang sama persis, dan hanya yang pertama punya
     * amplop yang bisa dibuka.
     */
    private function openEpochKey(DirectoryKeyEpoch $epoch): ?string
    {
        if ($this->memberId === null || $this->memberIdentitySeed === null) {
            return null;
        }

        $sealed = $epoch->envelopeFor(DirectoryKeyEpoch::index(
            $epoch->poolId,
            $epoch->epoch,
            Canonical::keypairFromSeed($this->memberIdentitySeed)['public_hex'],
        ));

        if ($sealed === null) {
            return null;
        }

        try {
            return MemberKeyEnvelope::open($sealed, $this->memberIdentitySeed);
        } catch (SealOpenFailed) {
            return null;
        }
    }

    /** @param  array<string, mixed>  $envelope */
    private function ingestSealed(array $envelope, int $now): IngestResult
    {
        try {
            $event = WireCodec::decodeDirectory($envelope);
        } catch (MalformedEnvelope $e) {
            return IngestResult::invalid($e->getMessage());
        }

        $hash = hash('sha256', (string) json_encode($envelope));

        $epochRow = DirectoryKeyEpochRecord::query()
            ->where('pool_id', $this->poolId)
            ->where('epoch', $event->epoch())
            ->first();

        if ($epochRow === null) {
            $this->quarantine($hash, $envelope, 'epoch:'.$event->epoch(), 'kunci epoch belum diterima', $now);

            return IngestResult::quarantined($hash, 'menunggu kunci epoch '.$event->epoch());
        }

        if (! $epochRow->readable()) {
            // BUKAN error, dan bukan diam: node ini memang bukan penerima epoch
            // itu. Dicatat supaya "aku tak bisa membaca directory pool ini"
            // terlihat sebagai keadaan, bukan disimpulkan dari tabel yang kosong.
            return IngestResult::invalid(
                'epoch '.$event->epoch().' bukan untuk node ini — amplop kunci tak tersedia',
                $hash,
            );
        }

        try {
            $inner = DirectorySeal::open(
                $event->sealed,
                $epochRow->epoch_key,
                WalletTopic::directoryFeedId($this->poolId),
                $event->objectType,
            );
        } catch (SealOpenFailed $e) {
            return IngestResult::invalid($e->getMessage(), $hash);
        }

        return $this->apply($event->objectType, $inner, $hash, $now);
    }

    /**
     * @param  array<string, mixed>  $inner
     */
    private function apply(string $objectType, array $inner, string $hash, int $now): IngestResult
    {
        $payload = $inner['payload'] ?? null;
        $signature = $inner['signature'] ?? null;
        $effectiveSequence = $inner['effective_sequence'] ?? null;

        if (! is_array($payload) || ! is_string($signature) || ! is_int($effectiveSequence)) {
            return IngestResult::invalid('isi segel directory tak berbentuk', $hash);
        }

        return match ($objectType) {
            DomainSeparation::OBJECT_MEMBERSHIP_CERT => $this->applyMembership($payload, $signature, $effectiveSequence, $hash, $now),
            DomainSeparation::OBJECT_WALLET_BINDING_CERT => $this->applyBinding($payload, $signature, $effectiveSequence, $hash, $now),
            DomainSeparation::OBJECT_MEMBER_ENDORSEMENT => $this->applyEndorsement($payload, $signature, $hash),
            default => IngestResult::invalid("object_type directory tak dikenal: {$objectType}", $hash),
        };
    }

    /** @param  array<string, mixed>  $payload */
    private function applyMembership(array $payload, string $signature, int $effectiveSequence, string $hash, int $now): IngestResult
    {
        $cert = MembershipCert::fromPayload($payload);

        if (! $cert->signatureValidFor($signature, $this->issuerPubkey)) {
            return IngestResult::invalid('signature issuer tidak sah untuk MembershipCert', $hash);
        }

        $already = MembershipRecord::query()
            ->where('member_id', $cert->memberId)
            ->where('effective_sequence', $effectiveSequence)
            ->where('status', $cert->status)
            ->exists();

        if ($already) {
            return IngestResult::duplicate($hash);
        }

        MembershipRecord::query()->create([
            'member_id' => $cert->memberId,
            'pool_id' => $cert->poolId,
            'member_identity_pubkey' => $cert->memberIdentityPubkey,
            'member_profile_hash' => $cert->memberProfileHash,
            'endorsement_refs' => $cert->endorsementRefs,
            'status' => $cert->status,
            'valid_from' => $cert->validFrom,
            'effective_sequence' => $effectiveSequence,
            'issuer_id' => $cert->issuerId,
            'payload' => $cert->payload(),
            'issuer_signature' => $signature,
            'recorded_at' => $now,
        ]);

        return IngestResult::valid($hash);
    }

    /** @param  array<string, mixed>  $payload */
    private function applyBinding(array $payload, string $signature, int $effectiveSequence, string $hash, int $now): IngestResult
    {
        $binding = WalletBindingCert::fromPayload($payload);

        if (! $binding->signatureValidFor($signature, $this->issuerPubkey)) {
            return IngestResult::invalid('signature issuer tidak sah untuk WalletBindingCert', $hash);
        }

        if (WalletBindingRecord::query()->whereKey($binding->bindingId)->where('status', $binding->status)->exists()) {
            return IngestResult::duplicate($hash);
        }

        WalletBindingRecord::query()->updateOrCreate(
            ['binding_id' => $binding->bindingId],
            [
                'account_id' => $binding->accountId,
                'member_id' => $binding->memberId,
                'pool_id' => $binding->poolId,
                'wallet_master_pubkey' => $binding->walletMasterPubkey,
                'active_spend_pubkey' => $binding->activeSpendPubkey,
                'key_version' => $binding->keyVersion,
                'recovery_policy_ref' => $binding->recoveryPolicyRef,
                'status' => $binding->status,
                'effective_sequence' => $effectiveSequence,
                'payload' => $binding->payload(),
                'issuer_signature' => $signature,
            ],
        );

        DirectoryEventRecord::query()->create([
            'event_type' => DirectoryEventRecord::TYPE_BINDING_ISSUED,
            'account_id' => $binding->accountId,
            'subject_ref' => $binding->bindingId,
            'payload' => $binding->payload(),
            'signature' => $signature,
            'recorded_at' => $now,
        ]);

        return IngestResult::valid($hash);
    }

    /** @param  array<string, mixed>  $payload */
    private function applyEndorsement(array $payload, string $signature, string $hash): IngestResult
    {
        $endorsement = MemberEndorsement::fromPayload($payload);

        $introducer = MembershipRecord::query()
            ->where('member_id', $endorsement->introducerMemberId)
            ->where('effective_sequence', '<=', $endorsement->introducerSequence)
            ->orderByDesc('effective_sequence')
            ->first();

        // Signature endorsement diverifikasi terhadap kunci INTRODUCER, bukan
        // kunci issuer: yang menjamin calon member adalah introducer-nya, dan
        // memverifikasinya dengan kunci issuer akan membuat issuer bisa
        // mengarang penjamin sebanyak yang ia mau.
        if ($introducer === null) {
            return IngestResult::invalid("introducer {$endorsement->introducerMemberId} tak dikenal pada sequence {$endorsement->introducerSequence}", $hash);
        }

        if (! $endorsement->signatureValidFor($signature, $introducer->member_identity_pubkey)) {
            return IngestResult::invalid('signature introducer tidak sah untuk endorsement', $hash);
        }

        if (EndorsementRecord::query()->whereKey($endorsement->endorsementId)->exists()) {
            return IngestResult::duplicate($hash);
        }

        EndorsementRecord::query()->create([
            'endorsement_id' => $endorsement->endorsementId,
            'request_id' => $endorsement->requestId,
            'introducer_member_id' => $endorsement->introducerMemberId,
            'pool_id' => $endorsement->poolId,
            'endorsed_at' => $endorsement->endorsedAt,
            'payload' => $endorsement->payload(),
            'introducer_signature' => $signature,
        ]);

        return IngestResult::valid($hash);
    }

    /** Putar ulang event directory yang menunggu kunci epoch yang kini sudah ada. */
    public function reprocessQuarantine(int $now): int
    {
        $released = 0;

        $waiting = QuarantinedEventRecord::query()
            ->where('kind', WireCodec::KIND_DIRECTORY)
            ->get();

        foreach ($waiting as $entry) {
            $epoch = (int) str_replace('epoch:', '', (string) $entry->waiting_for);

            $ready = DirectoryKeyEpochRecord::query()
                ->where('pool_id', $this->poolId)
                ->where('epoch', $epoch)
                ->exists();

            if (! $ready) {
                continue;
            }

            $result = $this->ingest($entry->envelope, $now);

            if ($result->outcome !== IngestOutcome::Quarantined) {
                QuarantinedEventRecord::query()->whereKey($entry->event_hash)->delete();
                $released++;
            }
        }

        return $released;
    }

    /** @param  array<string, mixed>  $envelope */
    private function quarantine(string $hash, array $envelope, string $waitingFor, string $reason, int $now): void
    {
        $existing = QuarantinedEventRecord::query()->whereKey($hash)->first();

        QuarantinedEventRecord::query()->updateOrCreate(
            ['event_hash' => $hash],
            [
                'feed_id' => WalletTopic::directoryFeedId($this->poolId),
                'kind' => WireCodec::KIND_DIRECTORY,
                'waiting_for' => $waitingFor,
                'reason' => $reason,
                'envelope' => $envelope,
                'received_at' => $now,
                'attempts' => ($existing?->attempts ?? 0) + 1,
            ],
        );
    }
}
