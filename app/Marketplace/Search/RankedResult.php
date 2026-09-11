<?php

namespace App\Marketplace\Search;

use App\Marketplace\Listing\Listing;
use App\Marketplace\Store\Models\SearchResult;

/** Satu hasil pencarian beserta skornya — `reason` dipakai UI/CLI menjelaskan kenapa ia di atas. */
final readonly class RankedResult
{
    public function __construct(
        public SearchResult $row,
        public Listing $listing,
        public float $score,
        public string $reason,
    ) {}
}
