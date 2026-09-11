<?php

namespace DLabs\DMarketLicensingKit\KeyVault\MachineId;

/**
 * Sumber machine-id per OS (45-key-protection.md). Machine-id BUKAN secret,
 * DILARANG masuk ledger/gossip/cert — hanya faktor tambahan KDF envelope
 * lokal (beda total dari `node_pubkey` device-identity licensing).
 */
interface MachineIdAdapter
{
    /** Namespace platform dipakai prefix normalisasi, mis. "darwin"/"windows"/"linux". */
    public function platformNamespace(): string;

    /** Machine-id mentah (belum dinormalisasi) dari OS ini. */
    public function current(): string;
}
