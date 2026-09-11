<?php

namespace DLabs\DMarketLicensingKit\Console\Commands;

use App\Licensing\License\LicensePayload;
use DLabs\DMarketLicensingKit\Issuance\LicenseBundleAssembler;
use DLabs\DMarketLicensingKit\Issuance\LicenseBundleMailboxSender;
use DLabs\DMarketLicensingKit\Issuance\Models\LicenseBundleVaultRecord;
use Illuminate\Console\Command;

/**
 * `license:bundle:send {license-id} {recipient-endpoint-id}` — assemble
 * LicenseBundle (Fase 3, `LicenseBundleAssembler`) lalu kirim via mailbox
 * generik kernel (Fase 4, `LicenseBundleMailboxSender`) — menggantikan
 * jalur file-based manual `license:bundle:export`/`import` untuk kasus
 * kedua node sudah bisa saling dial P2P.
 */
class LicenseBundleSendCommand extends Command
{
    protected $signature = 'license:bundle:send {license-id} {recipient-endpoint-id}';

    protected $description = 'Assemble+kirim LicenseBundle ke satu recipient via mailbox terenkripsi kernel';

    public function handle(LicenseBundleAssembler $assembler, LicenseBundleMailboxSender $sender): int
    {
        $licenseId = $this->argument('license-id');
        $recipient = $this->argument('recipient-endpoint-id');

        $payloadsByCommitment = [];
        foreach (LicenseBundleVaultRecord::query()->where('license_id', $licenseId)->get() as $row) {
            $payload = LicensePayload::fromArray($row->payload);
            $payloadsByCommitment[$payload->commitment()] = $payload;
        }

        if ($payloadsByCommitment === []) {
            $this->error("Tak ada LicensePayload privat tersimpan lokal utk license_id {$licenseId} (license_bundle_vault kosong).");

            return self::FAILURE;
        }

        try {
            $bundle = $assembler->assemble($licenseId, $payloadsByCommitment);
        } catch (\Throwable $e) {
            $this->error("Gagal assemble bundle: {$e->getMessage()}");

            return self::FAILURE;
        }

        try {
            $sender->send($bundle, $recipient);
        } catch (\Throwable $e) {
            $this->error("Gagal kirim bundle: {$e->getMessage()}");

            return self::FAILURE;
        }

        $this->info("LicenseBundle license_id={$licenseId} dikirim ke {$recipient} (id mailbox={$bundle->event->eventHash()}).");
        $this->comment('Fire-and-forget — konfirmasi terima lewat event `delivered` topic mailbox:'.\App\Licensing\Store\LicenseTopic::APP.":{$bundle->event->eventHash()} di SSE pengirim.");

        return self::SUCCESS;
    }
}
