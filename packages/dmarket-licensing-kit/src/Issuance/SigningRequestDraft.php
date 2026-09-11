<?php

namespace DLabs\DMarketLicensingKit\Issuance;

/**
 * Satu pengajuan cert yang siap masuk antrean signing-request.
 *
 * `holderPubkey` SELALU sudah ada di sini — pengaju wajib memegang key-nya
 * sendiri lebih dulu (envelope ber-passphrase di vault-nya). Antrean tak pernah
 * menggenerate key milik orang lain; itu invariant yang membedakan alur ini
 * dari prototipe pendaftaran key lama yang mengembalikan seed mentah.
 */
final readonly class SigningRequestDraft
{
    /**
     * @param  string[]  $productScope
     * @param  array  $certFields  Hasil `CertFieldSpec::build()` — field spesifik tipe saja.
     */
    public function __construct(
        public string $certType,
        public string $certId,
        public string $holderPubkey,
        public array $productScope,
        public int $notBefore,
        public int $notAfter,
        public array $certFields = [],
        public ?string $holderLabel = null,
        public string $source = 'local',
    ) {}
}
