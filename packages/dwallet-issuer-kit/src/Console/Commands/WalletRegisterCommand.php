<?php

namespace DLabs\DWalletIssuerKit\Console\Commands;

use App\Wallet\Cert\MembershipCert;
use App\Wallet\Cert\WalletBindingCert;
use App\Wallet\Holder\RecoveryPolicy;
use App\Wallet\Holder\WalletRegistrationRequest;
use App\Wallet\Ledger\Validation\TrustDirectoryView;
use App\Wallet\Store\Views\SqliteTrustDirectoryView;
use DLabs\DWalletIssuerKit\Issuance\IssuanceRejected;
use DLabs\DWalletIssuerKit\Issuance\WalletIssuanceService;
use Illuminate\Console\Command;

/**
 * Memproses satu `WalletRegistrationRequest` dari berkas JSON.
 *
 * Bentuk CLI, bukan HTTP: `12-wallet-creation.md §API konseptual` menyebut
 * endpoint, tapi di F2 belum ada transport (F3) dan belum ada plugin (UI).
 * Yang dibutuhkan sekarang adalah jalur yang bisa dijalankan sebagai **proses
 * tersendiri** — dan itu justru syarat untuk membuktikan atomicity: proses yang
 * dibunuh SIGKILL di tengah transaksi tidak bisa disimulasikan dari dalam test
 * yang sama.
 *
 * Berkas masukan tak pernah memuat kunci privat holder: yang dikirim ke issuer
 * hanya request + signature-nya.
 */
class WalletRegisterCommand extends Command
{
    protected $signature = 'dwallet:register {payload : berkas JSON berisi request, signature, dan recovery policy}
                            {--issuer-seed= : seed hex issuer (uji/ceremony; produksi memakai vault)}';

    protected $description = 'Terbitkan WalletBindingCert + account_open untuk satu registration request.';

    public function handle(): int
    {
        $data = json_decode(file_get_contents($this->argument('payload')), true);

        $request = new WalletRegistrationRequest(
            requestId: $data['request']['request_id'],
            poolId: $data['request']['pool_id'],
            memberId: $data['request']['member_id'],
            accountId: $data['request']['account_id'],
            walletMasterPubkey: $data['request']['wallet_master_pubkey'],
            activeSpendPubkey: $data['request']['active_spend_pubkey'],
            recoveryPolicyRef: $data['request']['recovery_policy_ref'],
            transportEndpointIds: $data['request']['transport_endpoint_ids'],
            walletLabel: $data['request']['wallet_label'],
            createdAt: $data['request']['created_at'],
        );

        $policy = new RecoveryPolicy(
            policyId: $data['recovery_policy']['policy_id'],
            poolId: $data['recovery_policy']['pool_id'],
            memberId: $data['recovery_policy']['member_id'],
            accountId: $data['recovery_policy']['account_id'],
            guardians: $data['recovery_policy']['guardians'],
            guardianQuorum: $data['recovery_policy']['guardian_quorum'],
            requireIssuerQuorum: $data['recovery_policy']['require_issuer_quorum'],
            coolingOffHours: $data['recovery_policy']['cooling_off_hours'],
            recoveryKeyEnrolled: $data['recovery_policy']['recovery_key_enrolled'],
            version: $data['recovery_policy']['version'],
            successionRef: $data['recovery_policy']['succession_ref'] ?? null,
        );

        // Directory dari TABEL kalau berkasnya tak membawa membership sendiri
        // (F3). Bentuk inline tetap ada karena `IssuanceAtomicityTest`
        // menjalankan command ini sebagai proses terpisah di atas DB yang
        // sengaja cuma berisi apa yang dibutuhkan uji itu.
        $directory = isset($data['membership'])
            ? $this->inlineDirectory($data['membership'])
            : new SqliteTrustDirectoryView;

        $service = new WalletIssuanceService(
            directory: $directory,
            issuerId: $data['issuer_id'],
            issuerSeedHex: (string) $this->option('issuer-seed'),
            policyBundleHash: $data['policy_bundle_hash'],
        );

        try {
            $receipt = $service->register(
                $request,
                $data['master_signature'],
                $data['member_signature'],
                $policy,
                $data['recovery_policy_member_signature'],
                $data['endorsement_refs'],
                $data['now'],
            );
        } catch (IssuanceRejected $e) {
            $this->error($e->getMessage());

            return self::FAILURE;
        }

        $this->line(json_encode($receipt->payload()));

        return self::SUCCESS;
    }

    /** @param  array<string, mixed>  $membership */
    private function inlineDirectory(array $membership): TrustDirectoryView
    {
        return new class($membership) implements TrustDirectoryView
        {
            public function __construct(private readonly array $membership) {}

            public function membershipFor(string $memberId, int $atSequence): ?MembershipCert
            {
                return $memberId === $this->membership['member_id']
                    ? new MembershipCert(
                        memberId: $this->membership['member_id'],
                        poolId: $this->membership['pool_id'],
                        memberIdentityPubkey: $this->membership['member_identity_pubkey'],
                        memberProfileHash: $this->membership['member_profile_hash'],
                        endorsementRefs: $this->membership['endorsement_refs'],
                        validFrom: $this->membership['valid_from'],
                        status: $this->membership['status'],
                        issuerId: $this->membership['issuer_id'],
                    )
                    : null;
            }

            public function bindingFor(string $bindingRef, int $atSequence): ?WalletBindingCert
            {
                return null;
            }

            public function bindingForAccount(string $accountId, int $atSequence): ?WalletBindingCert
            {
                return null;
            }
        };
    }
}
