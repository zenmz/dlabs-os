<?php

namespace App\Licensing\Store;

use App\Licensing\Cert\RootPolicy;

/**
 * Sumber `RootPolicy` per epoch. Root keys itu sendiri "dibake ke build"
 * (45-key-protection.md) — jadi resolver ini menjawab "apa root_keys/
 * threshold yang SAH pada epoch N", TERPISAH dari pertanyaan "apakah epoch
 * N pernah dibuka lewat root-rotate yang valid" (itu tanggung jawab
 * AuthorityIngestPipeline query ke store, lihat criterion G2 #8).
 */
interface RootPolicyResolver
{
    public function forEpoch(int $epoch): ?RootPolicy;
}
