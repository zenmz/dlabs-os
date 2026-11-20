<?php

namespace App\KeyVault\Console;

/** Passphrase policy: at least 14 characters or 5 space-separated words (loose diceware proxy, no dictionary check). */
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
