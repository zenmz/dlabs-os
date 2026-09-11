<?php

namespace App\Plugins\DMarketGovernance\Console\Commands;

use App\Licensing\DomainSeparation;
use DLabs\DMarketLicensingKit\Issuance\AuthorityEventBuilder;
use DLabs\DMarketLicensingKit\Issuance\IssuanceJournal;
use DLabs\DMarketLicensingKit\KeyVault\MachineId\MachineIdResolver;
use DLabs\DMarketLicensingKit\KeyVault\RootShareEnvelope;
use DLabs\DMarketLicensingKit\KeyVault\Support\KeyVaultPaths;
use Illuminate\Console\Command;

/**
 * Langkah 2 root ceremony (dijalankan TIAP root holder secara terpisah,
 * offline/device sendiri) — buka root share envelope-nya
 * (`key:root:generate-share`), tandatangani `signingBytes()` AuthorityEvent
 * yang sudah di-draft `governance:root:draft`, cetak {key_id, signature}
 * JSON ke stdout. `{holder}` = identitas share (sama argumen yang dipakai
 * saat `key:root:generate-share {holder}`) — dipakai SEKALIGUS sebagai
 * key_id entri root_signatures (lihat catatan asumsi di laporan akhir).
 */
class GovernanceRootSignShareCommand extends Command
{
    protected $signature = 'governance:root:sign-share {request-id} {holder}';

    protected $description = 'Buka root share holder & tandatangani AuthorityEvent yang di-draft (langkah 2 root ceremony) — cetak {key_id,signature} JSON';

    public function handle(IssuanceJournal $journal): int
    {
        $requestId = $this->argument('request-id');
        $holder = $this->argument('holder');

        $entry = $journal->find($requestId);
        if ($entry === null) {
            $this->error("Journal request {$requestId} tidak ditemukan — jalankan governance:root:draft dulu.");

            return self::FAILURE;
        }

        $unsigned = AuthorityEventBuilder::fromUnsignedPayload($entry->unsigned_payload['event']);

        $path = KeyVaultPaths::rootShare($holder);
        $rootShare = new RootShareEnvelope(DomainSeparation::NETWORK_ID, $path, MachineIdResolver::detect());

        if (! $rootShare->exists()) {
            $this->error("Root share holder \"{$holder}\" tidak ditemukan di {$path} — jalankan key:root:generate-share dulu.");

            return self::FAILURE;
        }

        $passphrase = $this->secret("Passphrase root share holder \"{$holder}\"");

        try {
            $unlocked = $rootShare->open($passphrase, time());
        } catch (\Throwable $e) {
            $this->error("Gagal buka root share: {$e->getMessage()}");

            return self::FAILURE;
        }

        $signature = $unlocked->sign($unsigned->signingBytes());

        $this->info("Signature holder \"{$holder}\" berhasil dibuat utk request {$requestId}.");
        $this->comment('Kirim JSON di bawah ini ke penyelenggara ceremony (via file/QR/channel aman):');
        $this->line(json_encode(['key_id' => $holder, 'signature' => $signature], JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES));

        return self::SUCCESS;
    }
}
