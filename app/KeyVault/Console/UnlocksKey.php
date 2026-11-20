<?php

namespace App\KeyVault\Console;

use App\KeyVault\EnvelopeDecryptionException;
use App\KeyVault\FailedAttemptTracker;
use App\KeyVault\HotKeyVault;
use App\KeyVault\MachineId\MachineIdResolver;
use App\KeyVault\Support\CertVaultRole;
use App\KeyVault\Support\KeyVaultPaths;
use App\KeyVault\Support\LocalCertOwnership;
use App\KeyVault\UnlockedKey;
use App\Licensing\DomainSeparation;
use RuntimeException;

/** Prompts for the passphrase and unlocks a role key; shared by the generic license:* / governance:* commands. */
trait UnlocksKey
{
    /**
     * Unlocks the key of a cert holder (operational-signer/reseller/release-signer) from its per-cert envelope.
     * An explicit `$role` is honored as-is; the role label does not affect unlocking since AAD comes from the envelope file.
     *
     * @throws RuntimeException if the location cannot be determined, the envelope is missing, or the passphrase is wrong
     */
    protected function unlockSigningKey(?string $role, ?string $certId, string $certType, int $now): UnlockedKey
    {
        if ($role !== null && $role !== '') {
            return $this->unlockRoleKey($role, $now);
        }

        if ($certId === null || $certId === '') {
            $this->error($this->certKeyHint($certType));
            throw new RuntimeException('Key location cannot be determined: both --cert-id and --role are empty.');
        }

        return $this->unlockRoleKey(CertVaultRole::path($certType, $certId), $now, CertVaultRole::envelopeRole($certType));
    }

    /**
     * @param  string  $role  envelope path relative to storage/licensing/keys/
     * @param  string|null  $envelopeRole  envelope role label when it differs from the path (per-cert flow)
     *
     * @throws RuntimeException if the envelope is missing or the passphrase is wrong (already printed via $this->error()).
     */
    protected function unlockRoleKey(string $role, int $now, ?string $envelopeRole = null): UnlockedKey
    {
        $vault = new HotKeyVault(
            $envelopeRole ?? $role, DomainSeparation::NETWORK_ID, KeyVaultPaths::envelope($role),
            MachineIdResolver::detect(), new FailedAttemptTracker(KeyVaultPaths::attempts($role)),
        );

        if (! $vault->exists()) {
            $this->error("Envelope \"{$role}\" not found.");
            $this->line($this->missingEnvelopeHint($role));
            throw new RuntimeException("Envelope role \"{$role}\" not found.");
        }

        $passphrase = $this->secret("Passphrase for key \"{$role}\"");

        // Non-interactive mode yields null, which would surface as a confusing TypeError in unlock().
        if ($passphrase === null || $passphrase === '') {
            $this->error('Empty passphrase: this command needs an interactive session (the passphrase cannot be passed as an option).');
            throw new RuntimeException('Empty passphrase.');
        }

        try {
            return $vault->unlock($passphrase, $now);
        } catch (EnvelopeDecryptionException $e) {
            $this->error($e->getMessage());
            throw $e;
        }
    }

    /** Hint shown when neither --cert-id nor --role is given: lists certs whose key exists on this machine. */
    private function certKeyHint(string $certType): string
    {
        $dir = CertVaultRole::dir($certType);
        $owned = LocalCertOwnership::certIdsFor($dir);

        if ($owned === []) {
            return "No {$dir} key on this machine: issue the cert through the DMarket Ops plugin first "
                .'(the key is created there), or pass --role if the envelope is elsewhere.';
        }

        return '--cert-id is required. Keys held by this machine: '.implode(', ', $owned)
            .". Example: --cert-id={$owned[0]}";
    }

    /** Envelope missing at the requested path: point at what exists instead of suggesting key:issue. */
    private function missingEnvelopeHint(string $role): string
    {
        $dir = str_contains($role, '/') ? explode('/', $role)[0] : null;

        if ($dir !== null) {
            $owned = LocalCertOwnership::certIdsFor($dir);

            return $owned === []
                ? "Vault directory \"{$dir}\" is empty: cert keys are created through the DMarket Ops plugin, not key:issue."
                : "{$dir} keys on this machine: ".implode(', ', $owned).'.';
        }

        return "Flat roles (buyer/merchant/reseller/...) are created with `key:issue {$role}`. "
            .'For cert-holder keys use --cert-id (per-cert envelope, created through the DMarket Ops plugin).';
    }
}
