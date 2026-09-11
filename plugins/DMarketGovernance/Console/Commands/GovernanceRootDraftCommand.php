<?php

namespace App\Plugins\DMarketGovernance\Console\Commands;

use App\Licensing\Governance\AuthorityEvent;
use DLabs\DMarketLicensingKit\Issuance\RootCeremonyDraft;
use Illuminate\Console\Command;
use Illuminate\Support\Str;

/**
 * Langkah 1 root ceremony (governance action root-authored) — bangun
 * AuthorityEvent UNSIGNED + journal `pending`. Tiap root holder lalu
 * menjalankan `governance:root:sign-share` secara terpisah, penyelenggara
 * mengumpulkan hasilnya lalu `governance:root:aggregate-publish`.
 */
class GovernanceRootDraftCommand extends Command
{
    protected $signature = 'governance:root:draft
        {action : cert-issue|cert-revoke|cascade-revoke|root-rotate}
        {--payload-file= : path JSON berisi payload action ybs (WAJIB)}
        {--request-id= : idempotency key eksplisit, default UUID acak}';

    protected $description = 'Draft AuthorityEvent root-authored UNSIGNED (langkah 1 root ceremony) — cetak request_id + event_hash utk dibagikan ke root holder';

    private const array ALLOWED_ACTIONS = [
        AuthorityEvent::ACTION_CERT_ISSUE,
        AuthorityEvent::ACTION_CERT_REVOKE,
        AuthorityEvent::ACTION_CASCADE_REVOKE,
        AuthorityEvent::ACTION_ROOT_ROTATE,
    ];

    public function handle(RootCeremonyDraft $draft): int
    {
        $action = $this->argument('action');
        if (! in_array($action, self::ALLOWED_ACTIONS, true)) {
            $this->error('action tak dikenal: '.$action.' (harus salah satu dari: '.implode(', ', self::ALLOWED_ACTIONS).').');

            return self::FAILURE;
        }

        $payloadFile = $this->option('payload-file');
        if ($payloadFile === null || $payloadFile === '') {
            $this->error('--payload-file wajib diisi (path JSON payload action ybs).');

            return self::FAILURE;
        }

        if (! is_file($payloadFile)) {
            $this->error("File tidak ditemukan: {$payloadFile}");

            return self::FAILURE;
        }

        $payload = json_decode(file_get_contents($payloadFile), true);
        if (! is_array($payload)) {
            $this->error("Isi {$payloadFile} bukan JSON object/array valid.");

            return self::FAILURE;
        }

        $requestId = $this->option('request-id') ?: (string) Str::uuid();

        try {
            $entry = $draft->draft($action, $payload, $requestId);
        } catch (\Throwable $e) {
            $this->error("Gagal draft: {$e->getMessage()}");

            return self::FAILURE;
        }

        $this->info("AuthorityEvent draft tersimpan (status: {$entry->status}).");
        $this->line('request_id: '.$entry->request_id);
        $this->line('event_hash: '.$entry->event_hash);
        $this->newLine();
        $this->comment('Bagikan request_id + event_hash ke tiap root holder — masing-masing jalankan:');
        $this->comment("  php artisan governance:root:sign-share {$entry->request_id} {holder}");
        $this->comment('Setelah share terkumpul >= threshold, jalankan governance:root:aggregate-publish.');

        return self::SUCCESS;
    }
}
