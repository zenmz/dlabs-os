<?php

namespace DLabs\DMarketLicensingKit\Issuance;

use RuntimeException;

/**
 * cert_id sudah punya request di antrean (pending/issued) — caller HTTP map ke
 * 409. Sengaja terpisah dari `CertIssuanceConflictException`: yang ini konflik
 * di ANTREAN (sebelum root menyentuh apa pun), yang itu konflik di LEDGER
 * (cert_id sudah dipakai cert aktif). Pesannya beda, tindak lanjutnya beda.
 */
class SigningRequestConflictException extends RuntimeException {}
