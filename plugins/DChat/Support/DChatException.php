<?php

namespace App\Plugins\DChat\Support;

use RuntimeException;

/** Exception carrying a translation KEY, so controllers can answer with the `{message,key,params}` contract. */
class DChatException extends RuntimeException
{
    public function __construct(
        public readonly string $key,
        public readonly array $params = [],
    ) {
        parent::__construct(__($key, $params));
    }
}
