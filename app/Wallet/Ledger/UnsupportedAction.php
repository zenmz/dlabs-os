<?php

namespace App\Wallet\Ledger;

use RuntimeException;

/**
 * Dilempar saat state machine bertemu action yang sah di kosakata protokol tapi
 * semantiknya belum ditegakkan di fase ini.
 *
 * Sengaja exception, bukan "abaikan saja": mengabaikan berarti block diterima
 * dengan efek nol, dan node yang sudah mengimplementasikannya akan punya state
 * berbeda untuk chain yang sama — perbedaan yang tak menimbulkan error di
 * kedua sisi dan baru ketahuan saat saldo dua orang tidak cocok.
 */
final class UnsupportedAction extends RuntimeException
{
    public static function for(Action $action): self
    {
        return new self("Action `{$action->value}` belum ditegakkan di lapisan ledger fase ini — ditolak, bukan diabaikan.");
    }
}
