<?php

namespace App\KeyVault\Support;

/** On-disk locations for KeyVault envelopes, attempt trackers and backups. */
final class KeyVaultPaths
{
    public static function envelope(string $role): string
    {
        return storage_path("licensing/keys/{$role}.envelope.json");
    }

    public static function attempts(string $role): string
    {
        return storage_path("licensing/keys/{$role}.attempts.json");
    }

    /** Glob pattern listing all envelopes under one role directory. */
    public static function envelopeGlob(string $roleDir): string
    {
        return storage_path("licensing/keys/{$roleDir}/*.envelope.json");
    }

    public static function rootShare(string $holder): string
    {
        return storage_path("licensing/root-shares/{$holder}.envelope.json");
    }

    public static function rootShareRecovery(string $holder): string
    {
        return storage_path("licensing/root-shares/{$holder}.recovery.json");
    }

    public static function backup(string $role, int $timestamp): string
    {
        return storage_path("licensing/backups/{$role}-{$timestamp}.envelope.json");
    }
}
