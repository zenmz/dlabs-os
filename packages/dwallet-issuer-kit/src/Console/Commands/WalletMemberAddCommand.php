<?php

namespace DLabs\DWalletIssuerKit\Console\Commands;

use App\Wallet\Cert\MembershipCert;
use App\Wallet\Store\Models\MembershipRecord;
use DLabs\DWalletIssuerKit\IssuerContext;
use Illuminate\Console\Command;

/**
 * Founder bootstrap: menerbitkan `MembershipCert` **tanpa endorsement**.
 *
 * Sah hanya untuk founder set yang ditetapkan genesis pool
 * (10-identity-and-trust-net.md: "Pool bootstrap memakai founder set yang
 * ditetapkan di genesis pool. Setelah jumlah member cukup, aturan 2 introducer
 * berlaku untuk member baru"). Tanpa jalur ini, aturan dua introducer tidak
 * pernah bisa dipenuhi oleh member pertama — tak ada seorang pun untuk
 * menjaminnya.
 *
 * Karena itu jalur ini **terbatas jumlahnya**: begitu pool punya member aktif
 * sebanyak `minimum_endorsements`, command ini menolak dan menyuruh memakai
 * `dwallet:member:join`. Kalau tidak, ia jadi pintu belakang permanen yang
 * membuat seluruh gerbang endorsement tak ada artinya.
 */
class WalletMemberAddCommand extends Command
{
    protected $signature = 'dwallet:member:add
        {member_id}
        {pubkey : pubkey identitas Ed25519 hex}
        {--sequence=0 : sequence ledger saat keanggotaan ini mulai berlaku}';

    protected $description = 'Terbitkan MembershipCert founder (tanpa endorsement) — hanya saat pool masih kosong';

    public function handle(IssuerContext $issuer): int
    {
        $poolId = $issuer->poolId();
        $minimum = (int) config('dwallet.minimum_endorsements');

        $activeFounders = MembershipRecord::query()
            ->where('pool_id', $poolId)
            ->where('status', MembershipCert::STATUS_ACTIVE)
            ->distinct()
            ->count('member_id');

        if ($activeFounders >= $minimum) {
            $this->error(
                "Pool {$poolId} sudah punya {$activeFounders} member aktif (cukup untuk {$minimum} introducer). ".
                'Pakai `dwallet:member:join` — jalur founder tidak boleh jadi pintu belakang permanen.'
            );

            return self::FAILURE;
        }

        $memberId = (string) $this->argument('member_id');

        if (MembershipRecord::query()->where('member_id', $memberId)->exists()) {
            $this->error("Member {$memberId} sudah ada.");

            return self::FAILURE;
        }

        $now = time();

        $cert = new MembershipCert(
            memberId: $memberId,
            poolId: $poolId,
            memberIdentityPubkey: (string) $this->argument('pubkey'),
            memberProfileHash: hash('sha256', 'founder:'.$memberId),
            endorsementRefs: [],
            validFrom: $now,
            status: MembershipCert::STATUS_ACTIVE,
            issuerId: $issuer->issuerId(),
        );

        MembershipRecord::query()->create([
            'member_id' => $cert->memberId,
            'pool_id' => $cert->poolId,
            'member_identity_pubkey' => $cert->memberIdentityPubkey,
            'member_profile_hash' => $cert->memberProfileHash,
            'endorsement_refs' => [],
            'status' => $cert->status,
            'valid_from' => $cert->validFrom,
            'effective_sequence' => (int) $this->option('sequence'),
            'issuer_id' => $cert->issuerId,
            'payload' => $cert->payload(),
            'issuer_signature' => $cert->signWith($issuer->seedHex()),
            'recorded_at' => $now,
        ]);

        $this->info("Founder {$memberId} terdaftar. Terbitkan dengan `dwallet:publish` sesudah epoch kunci ada.");

        return self::SUCCESS;
    }
}
