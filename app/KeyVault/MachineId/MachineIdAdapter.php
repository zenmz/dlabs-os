<?php

namespace App\KeyVault\MachineId;

/** Per-OS machine-id source; not a secret and must never enter ledger/gossip/certs, only the local envelope KDF. */
interface MachineIdAdapter
{
    /** Platform namespace used as normalization prefix, e.g. "darwin"/"windows"/"linux". */
    public function platformNamespace(): string;

    /** Raw (unnormalized) machine-id from this OS. */
    public function current(): string;
}
