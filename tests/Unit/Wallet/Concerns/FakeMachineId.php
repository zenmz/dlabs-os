<?php

namespace Tests\Unit\Wallet\Concerns;

use DLabs\DMarketLicensingKit\KeyVault\MachineId\MachineIdAdapter;

/** Machine id yang bisa diatur — "device berbeda" dalam test adalah nilai berbeda di sini. */
final class FakeMachineId implements MachineIdAdapter
{
    public function __construct(private readonly string $id) {}

    public function platformNamespace(): string
    {
        return 'test-platform';
    }

    public function current(): string
    {
        return $this->id;
    }
}
