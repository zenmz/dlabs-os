<?php

namespace App\Plugins\DMarketGovernance\Http\Controllers;

use App\Http\Controllers\Controller;
use App\Licensing\DomainSeparation;
use App\Licensing\Store\RootPolicyStore;
use DLabs\DMarketLicensingKit\Console\Commands\Concerns\ValidatesPassphrase;
use DLabs\DMarketLicensingKit\KeyVault\MachineId\MachineIdResolver;
use DLabs\DMarketLicensingKit\KeyVault\RootShareEnvelope;
use DLabs\DMarketLicensingKit\KeyVault\Support\KeyVaultPaths;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;

/**
 * Bootstrap root policy LEWAT UI — PROTOTIPE SENGAJA INSECURE. Beda dari
 * `RootCeremonyController` (yang cuma mengorkestrasi ceremony atas root yang
 * SUDAH ada, tak pernah menandatangani/menggenerate kunci), endpoint ini
 * menggenerate root share BARU di proses server — melanggar invariant "private
 * key tak pernah masuk server/browser" yang dipegang `key:root:generate-share`
 * CLI. Ini dibenarkan HANYA sebagai prototipe utk mendefinisikan alur/UX
 * bootstrap sebelum desktop UI native dibangun (lihat memory
 * project_native-desktop-ui-future-direction) — BUKAN pola aman produksi.
 *
 * Digerbang `licensing.allow_insecure_ui_bootstrap` (default false, env
 * LICENSING_INSECURE_UI_BOOTSTRAP) + guard "cuma bisa sekali" (menolak kalau
 * root_keys config aktif sudah terisi) supaya tak bisa overwrite root
 * produksi diam-diam.
 */
class RootBootstrapController extends Controller
{
    use ValidatesPassphrase;

    public function __construct(private readonly RootPolicyStore $rootPolicyStore) {}

    public function status(): JsonResponse
    {
        $policy = $this->rootPolicyStore->current();

        return response()->json([
            'bootstrapped' => count($policy->rootKeys) > 0,
            'insecure_mode_enabled' => (bool) config('licensing.allow_insecure_ui_bootstrap'),
            'threshold_default' => $policy->threshold,
        ]);
    }

    public function store(Request $request): JsonResponse
    {
        if (! config('licensing.allow_insecure_ui_bootstrap')) {
            return response()->json([
                'message' => 'Bootstrap UI nonaktif — prototipe insecure, cuma untuk lingkungan latihan/Docker (LICENSING_INSECURE_UI_BOOTSTRAP=true). JANGAN aktifkan di produksi.',
            ], 403);
        }

        if (count($this->rootPolicyStore->current()->rootKeys) > 0) {
            return response()->json([
                'message' => 'Root sudah di-bootstrap — endpoint ini menolak overwrite diam-diam.',
            ], 409);
        }

        $data = $request->validate([
            'holders' => 'required|array|min:2',
            'holders.*.key_id' => 'required|string|max:64',
            'holders.*.passphrase' => 'required|string',
            'threshold' => 'required|integer|min:1',
        ]);

        if ($data['threshold'] > count($data['holders'])) {
            return response()->json([
                'message' => "threshold ({$data['threshold']}) tak boleh lebih besar dari jumlah holder (".count($data['holders']).').',
            ], 422);
        }

        foreach ($data['holders'] as $holder) {
            if (! $this->passphraseMeetsPolicy($holder['passphrase'])) {
                return response()->json([
                    'message' => "passphrase holder \"{$holder['key_id']}\" terlalu lemah — minimal 14 karakter atau 5 kata dipisah spasi.",
                ], 422);
            }
        }

        $results = [];
        foreach ($data['holders'] as $holder) {
            $path = KeyVaultPaths::rootShare($holder['key_id']);
            $share = new RootShareEnvelope(DomainSeparation::NETWORK_ID, $path, MachineIdResolver::detect());
            if ($share->exists()) {
                return response()->json([
                    'message' => "Root share holder \"{$holder['key_id']}\" sudah ada di {$path} — hapus manual dulu kalau mau bootstrap ulang.",
                ], 409);
            }

            $envelope = $share->generate($holder['passphrase']);

            $results[] = [
                'key_id' => $holder['key_id'],
                'pubkey' => $envelope->publicKeyHex,
            ];
        }

        $this->rootPolicyStore->save(
            rootKeys: array_map(fn (array $h) => ['key_id' => $h['key_id'], 'pubkey' => $h['pubkey']], $results),
            threshold: $data['threshold'],
        );

        return response()->json([
            'holders' => $results,
            'threshold' => $data['threshold'],
            'message' => 'root_keys tersimpan ke database, langsung aktif — tak perlu restart/reload proses.',
        ], 201);
    }
}
