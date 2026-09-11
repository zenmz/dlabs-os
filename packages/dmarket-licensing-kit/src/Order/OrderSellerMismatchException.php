<?php

namespace DLabs\DMarketLicensingKit\Order;

use RuntimeException;

/**
 * Cert yang dipakai meng-approve bukan pemilik offer yang dipesan (atau
 * pemiliknya tak bisa ditentukan sama sekali). Caller HTTP map ke 403 — bukan
 * 422: bentuk request-nya sah dan state order-nya sah, yang salah adalah
 * IDENTITAS penerbit.
 *
 * `extends RuntimeException` mengikuti pola tetangganya di kit
 * (`CertIssuanceConflictException`, `EnvelopeDecryptionException`) supaya
 * pemanggil lama yang menangkap `Throwable` tetap menangkapnya.
 */
class OrderSellerMismatchException extends RuntimeException {}
