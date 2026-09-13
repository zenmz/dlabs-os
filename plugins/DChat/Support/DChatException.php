<?php

namespace App\Plugins\DChat\Support;

use RuntimeException;

/**
 * Galat yang tahu KUNCI terjemahannya, bukan cuma kalimatnya — supaya controller bisa
 * menjawab dengan kontrak `{message,key,params}` (ADR-029) tanpa mencocokkan string.
 */
class DChatException extends RuntimeException
{
    public function __construct(
        public readonly string $key,
        public readonly array $params = [],
    ) {
        parent::__construct(__($key, $params));
    }
}
