<?php

namespace App\Licensing\Store;

use App\Licensing\Cert\RootPolicy;
use App\Licensing\DomainSeparation;
use App\Models\Setting;
use InvalidArgumentException;

/**
 * Sumber `RootPolicy` yang SUNGGUHAN dipakai produksi (DB-backed via
 * `Setting`, key `licensing_root_policy`) — menggantikan pola lama yang
 * menulis `root_keys` langsung ke `config/licensing.php` lewat
 * `file_put_contents()` string-replace (rapuh, cuma bisa sekali, butuh
 * `octane:reload` manual). `current()`/`forEpoch()` query DB fresh tiap
 * panggil (tak ada cache in-memory) — jadi TIDAK butuh reload proses lagi
 * setelah `save()`.
 *
 * Fallback ke `config('licensing.root_policy')` (env-driven, `root_keys: []`
 * default) selama belum ada row Setting — perilaku fail-closed instalasi
 * baru tetap sama seperti sebelumnya.
 */
final class RootPolicyStore implements RootPolicyResolver
{
    private const SETTING_KEY = 'licensing_root_policy';

    public function current(): RootPolicy
    {
        $stored = Setting::where('key', self::SETTING_KEY)->value('value');
        $cfg = $stored ?? config('licensing.root_policy');

        return new RootPolicy(
            networkId: DomainSeparation::NETWORK_ID,
            epoch: (int) $cfg['epoch'],
            rootKeys: $cfg['root_keys'],
            threshold: (int) $cfg['threshold'],
            validFrom: (int) $cfg['valid_from'],
            validUntil: $cfg['valid_until'] !== null ? (int) $cfg['valid_until'] : null,
        );
    }

    public function forEpoch(int $epoch): ?RootPolicy
    {
        $policy = $this->current();

        return $policy->epoch === $epoch ? $policy : null;
    }

    /** @param array<int, array{key_id: string, pubkey: string}> $rootKeys */
    public function save(array $rootKeys, int $threshold, ?int $epoch = null, ?int $validFrom = null, ?int $validUntil = null): RootPolicy
    {
        // Guard integritas policy: pubkey wajib UNIK (kalau tidak, dedup
        // per-pubkey di verifyThresholdSignatures bikin threshold M-of-N tak
        // pernah tercapai / bisa disiasati 1 key), dan threshold harus dalam
        // rentang [1, jumlah key] — di luar itu = fail-open (<1) atau mustahil.
        $pubkeys = array_map(fn (array $k) => $k['pubkey'], $rootKeys);
        if (count($pubkeys) !== count(array_unique($pubkeys))) {
            throw new InvalidArgumentException('root_keys mengandung pubkey duplikat — tiap root key wajib pubkey unik.');
        }
        if ($threshold < 1 || $threshold > count($rootKeys)) {
            throw new InvalidArgumentException("threshold ({$threshold}) wajib antara 1 dan jumlah root key (".count($rootKeys).').');
        }

        $current = $this->current();

        Setting::updateOrCreate(['key' => self::SETTING_KEY], ['value' => [
            'epoch' => $epoch ?? $current->epoch,
            'threshold' => $threshold,
            'valid_from' => $validFrom ?? $current->validFrom,
            'valid_until' => $validUntil ?? $current->validUntil,
            'root_keys' => $rootKeys,
        ]]);

        return $this->current();
    }
}
