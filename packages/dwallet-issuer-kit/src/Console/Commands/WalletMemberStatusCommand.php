<?php

namespace DLabs\DWalletIssuerKit\Console\Commands;

use App\Wallet\Cert\MembershipCert;
use DLabs\DWalletIssuerKit\Issuance\IssuanceRejected;
use DLabs\DWalletIssuerKit\IssuerContext;
use Illuminate\Console\Command;

/**
 * Suspend/exit/aktifkan kembali seorang member.
 *
 * Menulis BARIS BARU di directory, bukan menimpa yang lama: block yang dulu sah
 * harus tetap dapat diverifikasi ulang pada sequence-nya sendiri (invariant #4).
 * Yang berubah adalah apa yang boleh terjadi MULAI sequence ini.
 */
class WalletMemberStatusCommand extends Command
{
    protected $signature = 'dwallet:member:status
        {member_id}
        {status : active|suspended|exited}
        {--sequence=0 : sequence ledger saat status baru mulai berlaku}';

    protected $description = 'Ubah status keanggotaan (menyebar ke seluruh peer lewat feed directory)';

    public function handle(IssuerContext $issuer): int
    {
        $status = (string) $this->argument('status');

        $allowed = [MembershipCert::STATUS_ACTIVE, MembershipCert::STATUS_SUSPENDED, MembershipCert::STATUS_EXITED];

        if (! in_array($status, $allowed, true)) {
            $this->error('Status harus salah satu dari: '.implode(', ', $allowed));

            return self::FAILURE;
        }

        try {
            $cert = $issuer->membership()->changeStatus(
                (string) $this->argument('member_id'),
                $status,
                (int) $this->option('sequence'),
                time(),
            );
        } catch (IssuanceRejected $e) {
            $this->error($e->getMessage());

            return self::FAILURE;
        }

        $this->info("Member {$cert->memberId} kini {$cert->status} mulai sequence ".$this->option('sequence').'.');
        $this->line('Terbitkan dengan `dwallet:publish` supaya peer lain ikut berhenti melayaninya.');

        return self::SUCCESS;
    }
}
