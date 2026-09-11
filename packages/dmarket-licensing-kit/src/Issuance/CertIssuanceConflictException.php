<?php

namespace DLabs\DMarketLicensingKit\Issuance;

use RuntimeException;

/**
 * Konflik domain yang caller HTTP biasanya map ke 409 (bukan 422 seperti
 * kegagalan validasi/signature biasa) — root belum bootstrap, atau cert_id
 * sudah dipakai cert aktif. Dipisah dari `InvalidArgumentException` biasa
 * supaya `CertIssuanceCeremony::issue()` bisa dipakai bareng oleh beberapa
 * controller tanpa masing-masing menebak status code dari isi pesan.
 */
class CertIssuanceConflictException extends RuntimeException {}
