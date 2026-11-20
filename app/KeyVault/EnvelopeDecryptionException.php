<?php

namespace App\KeyVault;

use RuntimeException;

/** Thrown when unlock fails; the message is deliberately generic so it does not leak the cause to an attacker. */
final class EnvelopeDecryptionException extends RuntimeException {}
