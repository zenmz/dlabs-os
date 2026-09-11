<?php

namespace Tests\Feature\Licensing\Concerns;

use App\Licensing\Cert\RootPolicy;
use App\Licensing\Store\RootPolicyResolver;
use App\Licensing\Store\StaticRootPolicyResolver;
use App\Models\Setting;
use DLabs\DMarketLicensingKit\KeyVault\MachineId\MachineIdResolver;
use DLabs\DMarketLicensingKit\KeyVault\RootShareEnvelope;
use DLabs\DMarketLicensingKit\KeyVault\Support\KeyVaultPaths;

/**
 * Root share SUNGGUHAN untuk test yang menembus ceremony penuh (unlock share →
 * sign struct → sign wrapper → publish). Beda dari `BuildsLicenseFixtures` yang
 * membangun struct cert langsung dari seed: di sini yang diuji justru jalur
 * passphrase-nya, jadi envelope-nya harus benar-benar ada di disk.
 *
 * Cakupan ceremony jalur ini (sebelumnya di `RootKeyRegistrationControllerTest`,
 * milik plugin yang sudah dihapus) dipertahankan di sini.
 *
 * Trait ini SENGAJA tak mendefinisikan `tearDown()` — test pemakainya memanggil
 * `cleanupRootShares()` di tearDown-nya sendiri, konsisten dengan cara
 * `BuildsLicenseFixtures` dipakai.
 */
trait BuildsRootCeremonyFixtures
{
    protected int $rootCeremonyEpoch = 1;

    protected string $rootSharePassphrase = 'test-root-ceremony-passphrase-2026';

    /** @var string[] */
    protected array $rootShareHolders = [];

    /**
     * Bikin root share nyata di storage untuk tiap holder.
     *
     * @param  string[]  $holderIds
     * @return array<int, array{key_id: string, pubkey: string}>
     */
    protected function generateRootShares(array $holderIds): array
    {
        $this->rootShareHolders = array_merge($this->rootShareHolders, $holderIds);

        $rootKeys = [];
        foreach ($holderIds as $holderId) {
            $share = new RootShareEnvelope('dlabsos-production-v1', KeyVaultPaths::rootShare($holderId), MachineIdResolver::detect());
            $envelope = $share->generate($this->rootSharePassphrase);
            $rootKeys[] = ['key_id' => $holderId, 'pubkey' => $envelope->publicKeyHex];
        }

        return $rootKeys;
    }

    /**
     * Aktifkan root policy di DUA tempat, keduanya perlu:
     * - `Setting` row, karena controller inject `RootPolicyStore` konkret (DB-backed);
     * - rebind `RootPolicyResolver`, karena service kit lewat DI interface.
     *
     * @param  array<int, array{key_id: string, pubkey: string}>  $rootKeys
     */
    protected function activateRootPolicy(array $rootKeys, int $threshold): void
    {
        Setting::updateOrCreate(['key' => 'licensing_root_policy'], ['value' => [
            'epoch' => $this->rootCeremonyEpoch,
            'root_keys' => $rootKeys,
            'threshold' => $threshold,
            'valid_from' => 0,
            'valid_until' => null,
        ]]);

        $policy = new RootPolicy(
            networkId: 'dlabsos-production-v1',
            epoch: $this->rootCeremonyEpoch,
            rootKeys: $rootKeys,
            threshold: $threshold,
            validFrom: 0,
            validUntil: null,
        );

        $this->app->forgetInstance(RootPolicyResolver::class);
        $this->app->singleton(RootPolicyResolver::class, fn () => new StaticRootPolicyResolver([$this->rootCeremonyEpoch => $policy]));
    }

    /**
     * Payload `root_signers` — bentuk yang divalidasi endpoint issue.
     *
     * @param  string[]  $holderIds
     * @return array<int, array{holder: string, passphrase: string}>
     */
    protected function signers(array $holderIds): array
    {
        return array_map(fn (string $id) => [
            'holder' => $id,
            'passphrase' => $this->rootSharePassphrase,
        ], $holderIds);
    }

    protected function cleanupRootShares(): void
    {
        foreach ($this->rootShareHolders as $holderId) {
            @unlink(KeyVaultPaths::rootShare($holderId));
        }
    }
}
