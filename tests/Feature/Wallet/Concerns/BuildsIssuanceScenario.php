<?php

namespace Tests\Feature\Wallet\Concerns;

use App\Support\Canonical;
use App\Wallet\AccountId;
use App\Wallet\Cert\MembershipCert;
use App\Wallet\Holder\RecoveryPolicy;
use App\Wallet\Holder\WalletActivationReceipt;
use App\Wallet\Holder\WalletRegistrationRequest;
use App\Wallet\KeyVault\WalletKeyBundle;
use DLabs\DWalletIssuerKit\Issuance\WalletIssuanceService;
use Tests\Unit\Wallet\Concerns\InMemoryViews;

/**
 * Satu member + satu bundle kunci sungguhan, siap didaftarkan.
 *
 * Kuncinya nyata (ed25519 dari entropi) dan signature-nya benar-benar dibuat,
 * bukan string tempel: yang diuji di ronde ini justru apakah bukti kepemilikan
 * benar-benar diperiksa, dan itu mustahil dibuktikan dengan tanda tangan palsu
 * yang kebetulan tak pernah diverifikasi.
 */
trait BuildsIssuanceScenario
{
    protected InMemoryViews $views;

    protected WalletKeyBundle $bundle;

    protected string $memberIdentitySeed;

    protected string $issuerSeed;

    protected string $memberId = 'member_budi';

    protected string $poolId = 'pool_koperasi_a';

    protected function bootIssuance(): void
    {
        $this->views = new InMemoryViews;
        $this->bundle = WalletKeyBundle::generate(1_767_400_000);
        $this->memberIdentitySeed = bin2hex(random_bytes(32));
        $this->issuerSeed = bin2hex(random_bytes(32));

        $this->views->memberships[$this->memberId] = new MembershipCert(
            memberId: $this->memberId,
            poolId: $this->poolId,
            memberIdentityPubkey: Canonical::keypairFromSeed($this->memberIdentitySeed)['public_hex'],
            memberProfileHash: str_repeat('a1', 32),
            endorsementRefs: ['endorsement_rani', 'endorsement_dedi'],
            validFrom: 1_767_312_000,
            status: MembershipCert::STATUS_ACTIVE,
            issuerId: 'issuer_a',
        );
    }

    protected function service(): WalletIssuanceService
    {
        return new WalletIssuanceService(
            directory: $this->views,
            issuerId: 'issuer_a',
            issuerSeedHex: $this->issuerSeed,
            policyBundleHash: str_repeat('b2', 32),
        );
    }

    protected function accountId(): string
    {
        return AccountId::derive($this->bundle->publicKeys()['wallet_master_pubkey']);
    }

    protected function request(string $requestId = 'walletreq_0001', ?WalletKeyBundle $bundle = null): WalletRegistrationRequest
    {
        $bundle ??= $this->bundle;
        $keys = $bundle->publicKeys();

        return new WalletRegistrationRequest(
            requestId: $requestId,
            poolId: $this->poolId,
            memberId: $this->memberId,
            accountId: $bundle->accountId,
            walletMasterPubkey: $keys['wallet_master_pubkey'],
            activeSpendPubkey: $keys['active_spend_pubkey'],
            recoveryPolicyRef: 'recoverypolicy_budi_v1',
            transportEndpointIds: ['endpoint_budi_hp'],
            walletLabel: 'Utama',
            createdAt: 1_767_400_100,
        );
    }

    protected function recoveryPolicy(
        bool $recoveryKeyEnrolled = true,
        int $guardianQuorum = 2,
        int $guardianCount = 3,
        ?string $accountId = null,
    ): RecoveryPolicy {
        $guardians = [];

        for ($i = 0; $i < $guardianCount; $i++) {
            $guardians[] = [
                'member_id' => "member_guardian_{$i}",
                'recovery_ack_pubkey' => Canonical::keypairFromSeed(str_pad(dechex(600 + $i), 64, '0', STR_PAD_LEFT))['public_hex'],
            ];
        }

        return new RecoveryPolicy(
            policyId: 'recoverypolicy_budi_v1',
            poolId: $this->poolId,
            memberId: $this->memberId,
            accountId: $accountId ?? $this->bundle->accountId,
            guardians: $guardians,
            guardianQuorum: $guardianQuorum,
            requireIssuerQuorum: true,
            coolingOffHours: 72,
            recoveryKeyEnrolled: $recoveryKeyEnrolled,
            version: 1,
        );
    }

    /** @return array{0: string, 1: string} master + member signature atas request */
    protected function signatures(WalletRegistrationRequest $request, ?WalletKeyBundle $bundle = null): array
    {
        $bundle ??= $this->bundle;

        return [
            $request->signWith($bundle->masterSeedHex),
            $request->signWith($this->memberIdentitySeed),
        ];
    }

    /** Registrasi jalur bahagia — titik awal test lain. */
    protected function registerHappyPath(string $requestId = 'walletreq_0001'): WalletActivationReceipt
    {
        $request = $this->request($requestId);
        [$master, $member] = $this->signatures($request);

        return $this->service()->register(
            $request,
            $master,
            $member,
            $this->recoveryPolicy(),
            'sig-member-policy',
            ['endorsement_rani', 'endorsement_dedi'],
            1_767_400_200,
        );
    }
}
