<?php

namespace App\Marketplace\Search;

/** Hasil pengiriman satu query: id-nya + ke siapa saja ia benar-benar terkirim. */
final readonly class SearchDispatch
{
    /** @param  string[]  $peers */
    public function __construct(public string $queryId, public array $peers) {}
}
