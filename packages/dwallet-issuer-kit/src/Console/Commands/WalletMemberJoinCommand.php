<?php

namespace DLabs\DWalletIssuerKit\Console\Commands;

use App\Wallet\Cert\MemberEndorsement;
use App\Wallet\Cert\MembershipRequest;
use DLabs\DWalletIssuerKit\Issuance\IssuanceRejected;
use DLabs\DWalletIssuerKit\IssuerContext;
use Illuminate\Console\Command;

/**
 * Terbitkan `MembershipCert` dari sebuah `MembershipRequest` + endorsement
 * introducer, dari berkas JSON.
 *
 * Berkasnya berisi permintaan, signature calon member atas permintaannya
 * sendiri (proof-of-possession), dan daftar endorsement beserta tanda tangan
 * masing-masing introducer. Yang TIDAK pernah ada di berkas ini: kunci privat
 * siapa pun — semuanya sudah berbentuk tanda tangan saat sampai ke issuer.
 */
class WalletMemberJoinCommand extends Command
{
    protected $signature = 'dwallet:member:join
        {payload : berkas JSON berisi request, signature, dan endorsements}
        {--sequence=0 : sequence ledger saat keanggotaan mulai berlaku}';

    protected $description = 'Terbitkan MembershipCert lewat gerbang endorsement (minimal 2 introducer aktif berbeda)';

    public function handle(IssuerContext $issuer): int
    {
        $data = json_decode((string) file_get_contents($this->argument('payload')), true);

        $request = new MembershipRequest(
            requestId: $data['request']['request_id'],
            poolId: $data['request']['pool_id'],
            displayName: $data['request']['display_name'],
            memberIdentityPubkey: $data['request']['member_identity_pubkey'],
            profilePhotoHash: $data['request']['profile_photo_hash'] ?? null,
            contactEndpointIds: $data['request']['contact_endpoint_ids'],
            createdAt: $data['request']['created_at'],
        );

        $endorsements = array_map(
            fn (array $e) => [
                'endorsement' => MemberEndorsement::fromPayload($e['payload']),
                'signature' => $e['signature'],
            ],
            $data['endorsements'],
        );

        try {
            $cert = $issuer->membership()->issue(
                $request,
                $data['request_signature'],
                $endorsements,
                $data['member_id'],
                (int) $this->option('sequence'),
                time(),
            );
        } catch (IssuanceRejected $e) {
            $this->error($e->getMessage());

            return self::FAILURE;
        }

        $this->line(json_encode($cert->payload()));

        // Pengingat, bukan basa-basi: gerbang trust kernel menolak event feed
        // dari peer yang BUKAN kontak. Member baru yang tak dijadikan kontak tak
        // akan pernah menerima satu pun event directory, dan gejalanya diam
        // total — bukan error yang bisa dicari.
        $this->warn(
            'Jangan lupa jadikan endpoint member ini KONTAK di issuer dan sesama member ('
            .implode(', ', $request->contactEndpointIds).') — tanpa itu ia tak akan menerima apa pun.'
        );

        return self::SUCCESS;
    }
}
