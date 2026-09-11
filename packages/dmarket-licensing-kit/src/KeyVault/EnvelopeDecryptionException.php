<?php

namespace DLabs\DMarketLicensingKit\KeyVault;

use RuntimeException;

/**
 * Dilempar saat unlock gagal (passphrase/machine-id/AAD salah, atau file
 * corrupt) — pesan SENGAJA generik, tidak membedakan penyebab, supaya
 * tidak membocorkan info ke penyerang (05-design-invariants.md).
 */
final class EnvelopeDecryptionException extends RuntimeException {}
