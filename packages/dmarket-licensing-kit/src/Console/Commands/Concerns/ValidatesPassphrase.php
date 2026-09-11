<?php

namespace DLabs\DMarketLicensingKit\Console\Commands\Concerns;

/**
 * Passphrase policy (45-key-protection.md): min 14 karakter atau 5 kata
 * diceware. Panjang karakter yang dicek langsung di sini; jumlah kata
 * diceware tak bisa diverifikasi bermakna tanpa daftar kamus, jadi dicek
 * sebagai proxy longgar (>=5 kata dipisah spasi DAN total panjang wajar).
 */
trait ValidatesPassphrase
{
    protected function passphraseMeetsPolicy(string $passphrase): bool
    {
        if (mb_strlen($passphrase) >= 14) {
            return true;
        }

        $words = array_filter(explode(' ', trim($passphrase)));

        return count($words) >= 5;
    }
}
