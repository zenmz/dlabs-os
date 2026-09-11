<?php

namespace App\Wallet\Store;

use App\Wallet\Ledger\Fork\CanonicalView;

/**
 * Dari mana block yang dilipat jadi state berasal.
 *
 * Ada dua jawaban dan keduanya sah **di node yang berbeda**: penerbit melipat
 * chain-nya sendiri, replika melipat cabang canonical dari apa yang ia dengar.
 * Yang membuat ini interface alih-alih satu query adalah perbedaan sikapnya
 * terhadap fork — di sisi penerbit fork adalah bug yang ditolak DB, di sisi
 * replika ia data yang wajib disimpan lengkap. Menyatukan keduanya berarti
 * salah satu sikap itu diam-diam hilang.
 */
interface LedgerBlockSource
{
    public function canonicalView(string $issuerId): CanonicalView;
}
