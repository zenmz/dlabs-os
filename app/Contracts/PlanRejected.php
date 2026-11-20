<?php

namespace App\Contracts;

use App\Support\ApiMessage;
use InvalidArgumentException;

/** Permanent rejection of a plan in {@see ProjectTracker}; the message is translated and `key()`+`params()` follow {@see ApiMessage}. */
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
