<?php

namespace App\Contracts;

use App\Support\ApiMessage;
use InvalidArgumentException;

/**
 * Penolakan permanen atas rencana di {@see ProjectTracker}: mengulang dengan masukan sama
 * tak akan berhasil. Pesannya sudah diterjemahkan; `key()`+`params()` mengikuti kontrak
 * {@see ApiMessage} supaya klien bisa menerjemahkan ulang.
 */
final class PlanRejected extends InvalidArgumentException
{
    /** @param  array<string, scalar|null>  $params */
    public function __construct(private readonly string $key, private readonly array $params = [])
    {
        parent::__construct((string) __($key, $params));
    }

    public function key(): string
    {
        return $this->key;
    }

    /** @return array<string, scalar|null> */
    public function params(): array
    {
        return $this->params;
    }
}
