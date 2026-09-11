<?php

namespace App\Wallet\KeyVault;

enum AppUnlockState: string
{
    case Locked = 'locked';
    case Unlocked = 'unlocked';
    case Lockout = 'lockout';
}
