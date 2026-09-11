<?php

namespace DLabs\DWalletIssuerKit\Console\Commands;

use App\Wallet\Cert\MembershipCert;
use App\Wallet\Store\Models\DirectoryKeyEpochRecord;
use App\Wallet\Store\Models\MembershipRecord;
use DLabs\DWalletIssuerKit\IssuerContext;
use Illuminate\Console\Command;

/**
 * Buka epoch kunci directory baru dan terbitkan amplopnya ke seluruh member
 * aktif.
 *
 * Wajib dijalankan **sebelum** event directory pertama: penerbitan tanpa epoch
 * gagal keras (lihat `PoolPublisher::currentEpoch()`), dan itu disengaja —
 * "sementara ini plain dulu" adalah bagaimana isi directory bocor ke seluruh
 * mesh, dan tak ada yang akan ingat mengembalikannya.
 *
 * Dijalankan lagi setiap kali komposisi member berubah dengan cara yang
 * seharusnya mencabut akses baca (member keluar). Menambah member tidak wajib
 * memicu rotasi — tapi member baru tak akan bisa membaca event yang tersegel
 * dengan epoch yang amplopnya bukan untuknya, jadi praktisnya rotasi dilakukan
 * juga saat ada anggota baru.
 */
class WalletEpochRotateCommand extends Command
{
    protected $signature = 'dwallet:epoch:rotate {--peer=* : endpoint_id peer bootstrap}';

    protected $description = 'Terbitkan epoch kunci directory baru untuk seluruh member aktif pool';

    public function handle(IssuerContext $issuer): int
    {
        $poolId = $issuer->poolId();

        // Satu baris per member: status TERBARU yang berlaku. Member yang
        // baris terakhirnya bukan `active` tidak menerima amplop epoch baru —
        // itulah bentuk konkret "pencabutan akses baca", bukan permintaan
        // supaya ia melupakan kunci lama.
        $active = [];

        foreach (MembershipRecord::query()->where('pool_id', $poolId)->orderBy('effective_sequence')->get() as $row) {
            $active[$row->member_id] = $row->status === MembershipCert::STATUS_ACTIVE ? $row->member_identity_pubkey : null;
        }

        $recipients = array_filter($active);

        if ($recipients === []) {
            $this->error('Tak ada member aktif di pool '.$poolId.' — epoch tanpa penerima tak berguna.');

            return self::FAILURE;
        }

        $next = (int) DirectoryKeyEpochRecord::query()->where('pool_id', $poolId)->max('epoch') + 1;

        $epoch = $issuer->publisher()->rotateDirectoryEpoch($recipients, $next, time(), $this->option('peer'));

        $this->info("Epoch {$epoch->epoch} terbit untuk ".count($recipients).' member: '.implode(', ', array_keys($recipients)));

        return self::SUCCESS;
    }
}
