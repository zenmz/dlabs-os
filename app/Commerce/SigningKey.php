<?php

namespace App\Commerce;

/** Signing key used by the order protocol, so `App\Commerce\Order\*` does not depend on where the key comes from. */
interface SigningKey
{
    public function sign(string $bytes): string;

    /** Hex ed25519 public key identifying the signer in wire objects. */
    public function publicKey(): string;
}
