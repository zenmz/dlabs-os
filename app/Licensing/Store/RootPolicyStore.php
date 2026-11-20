<?php

namespace App\Licensing\Store;

use App\Licensing\Cert\RootPolicy;
use App\Licensing\DomainSeparation;
use App\Models\Setting;
use InvalidArgumentException;

/** DB-backed `RootPolicy` (Setting key `licensing_root_policy`), read fresh each call; falls back to `config('licensing.root_policy')` when unset. */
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
        // Unique pubkeys (per-pubkey dedup would otherwise break M-of-N) and 1 <= threshold <= key count (else fail-open or impossible).
        $pubkeys = array_map(fn (array $k) => $k['pubkey'], $rootKeys);
        if (count($pubkeys) !== count(array_unique($pubkeys))) {
            throw new InvalidArgumentException('root_keys contains a duplicate pubkey; every root key must have a unique pubkey.');
        }
        if ($threshold < 1 || $threshold > count($rootKeys)) {
            throw new InvalidArgumentException("threshold ({$threshold}) must be between 1 and the number of root keys (".count($rootKeys).').');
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
