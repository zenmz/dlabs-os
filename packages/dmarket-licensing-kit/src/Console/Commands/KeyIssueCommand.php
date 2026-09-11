<?php

namespace DLabs\DMarketLicensingKit\Console\Commands;

use App\Licensing\DomainSeparation;
use DLabs\DMarketLicensingKit\Console\Commands\Concerns\ValidatesPassphrase;
use DLabs\DMarketLicensingKit\KeyVault\FailedAttemptTracker;
use DLabs\DMarketLicensingKit\KeyVault\HotKeyVault;
use DLabs\DMarketLicensingKit\KeyVault\KeyEnvelope;
use DLabs\DMarketLicensingKit\KeyVault\MachineId\MachineIdResolver;
use DLabs\DMarketLicensingKit\KeyVault\Support\KeyVaultPaths;
use Illuminate\Console\Command;

class KeyIssueCommand extends Command
{
    private const array ROLES = [
        KeyEnvelope::ROLE_OPERATIONAL_ADMIN,
        KeyEnvelope::ROLE_RESELLER,
        KeyEnvelope::ROLE_RELEASE_SIGNER,
        KeyEnvelope::ROLE_BUYER,
        KeyEnvelope::ROLE_MERCHANT,
    ];

    use ValidatesPassphrase;

    protected $signature = 'key:issue {role : operational-admin|reseller|release-signer|buyer|merchant}';

    protected $description = 'Generate hot-key baru (envelope Argon2id+XChaCha20-Poly1305, machine-bound)';

    public function handle(): int
    {
        $role = $this->argument('role');

        if (! in_array($role, self::ROLES, true)) {
            $this->error('Role tidak dikenal. Pilihan: '.implode(', ', self::ROLES));

            return self::FAILURE;
        }

        $vault = new HotKeyVault(
            $role, DomainSeparation::NETWORK_ID, KeyVaultPaths::envelope($role),
            MachineIdResolver::detect(), new FailedAttemptTracker(KeyVaultPaths::attempts($role)),
        );

        if ($vault->exists()) {
            $this->error("Envelope role \"{$role}\" sudah ada. Pakai `key:rewrap` (ganti passphrase) atau `key:rotate` (ganti key).");

            return self::FAILURE;
        }

        $passphrase = $this->secret('Passphrase (min 14 karakter atau 5 kata diceware)');
        if (! $this->passphraseMeetsPolicy($passphrase)) {
            $this->error('Passphrase terlalu lemah — minimal 14 karakter atau 5 kata dipisah spasi.');

            return self::FAILURE;
        }

        $confirm = $this->secret('Ulangi passphrase');
        if (! hash_equals($passphrase, $confirm)) {
            $this->error('Passphrase tidak cocok.');

            return self::FAILURE;
        }

        $envelope = $vault->generate($passphrase);

        $this->info("Key role \"{$role}\" berhasil digenerate.");
        $this->line("Public key: {$envelope->publicKeyHex}");
        $this->line('Envelope: '.KeyVaultPaths::envelope($role));
        $this->warn('Passphrase TIDAK disimpan di mana pun — catat di password manager terpisah. Kalau hilang, key ini tak bisa dipulihkan (bukan machine-loss recovery, lihat `key:rotate`).');

        return self::SUCCESS;
    }
}
