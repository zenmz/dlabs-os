<?php

namespace Tests\Unit\Licensing\Concerns;

use App\Licensing\Canonical;

/** Helper deterministik utk seed/keypair ed25519 di test — bukan aman produksi. */
trait GeneratesTestKeys
{
    protected function seed(int $n): string
    {
        return str_pad(dechex($n), 64, '0', STR_PAD_LEFT);
    }

    /** @return array{public: string, secret: string, public_hex: string} */
    protected function keypair(int $n): array
    {
        return Canonical::keypairFromSeed($this->seed($n));
    }
}
