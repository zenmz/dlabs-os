<?php

/**
 * Regenerator vektor emas DWallet (F0 + F1a).
 *
 *     php tests/Fixtures/wallet/generate.php
 *
 * JANGAN dijalankan untuk "memperbaiki" test yang merah. Vektor ini justru ada
 * supaya pergeseran byte terlihat: kalau `SignedStructVectorTest` gagal,
 * jawabannya hampir selalu "ada yang berubah dan tidak seharusnya", bukan
 * "vektornya perlu di-update". Regenerasi sah hanya bersamaan kenaikan
 * `DomainSeparation::SCHEMA_VERSION` — dan saat itu terjadi, seluruh signature
 * versi lama memang tidak lagi berlaku.
 *
 * Bukan bagian test suite (folder Fixtures tidak dipindai PHPUnit).
 */
require dirname(__DIR__, 3).'/vendor/autoload.php';

use App\Support\Canonical;
use App\Wallet\DomainSeparation;
use Tests\Unit\Wallet\Concerns\BuildsSampleStructs;

$builder = new class
{
    use BuildsSampleStructs;

    public function all(): array
    {
        return $this->sampleStructs();
    }

    public function seedHex(int $n): string
    {
        return $this->seed($n);
    }

    public function kp(int $n): array
    {
        return $this->keypair($n);
    }

    public function seedIndex(string $name): int
    {
        return $this->signerSeedIndex($name);
    }
};

$canonicalVectors = [
    'empty_object' => ['payload' => []],
    'simple' => ['payload' => ['b' => 2, 'a' => 1]],
    'nested_with_null' => ['payload' => ['z' => null, 'a' => ['y' => 1, 'x' => [3, 1, 2]]]],
    'unicode_string' => ['payload' => ['name' => 'Léon Ω']],
    'bool_and_int' => ['payload' => ['t' => true, 'f' => false, 'n' => -7]],
    'fine_mg_besar' => ['payload' => ['fine_mg' => PHP_INT_MAX]],
];

foreach ($canonicalVectors as $name => $case) {
    $canonical = Canonical::encode($case['payload']);
    $canonicalVectors[$name]['canonical'] = $canonical;
    $canonicalVectors[$name]['sha256_hex'] = Canonical::sha256Hex($canonical);
}

$signSeed = $builder->seedHex(99);
$signBytes = Canonical::signingBytes(DomainSeparation::TAG, DomainSeparation::OBJECT_MEMBERSHIP_CERT, ['a' => 1]);

$structVectors = [];

foreach ($builder->all() as $name => $struct) {
    $seedN = $builder->seedIndex($name);

    $structVectors[$name] = [
        'object_type' => $struct->objectType(),
        'payload' => json_decode(json_encode($struct->payload()), true),
        'canonical' => Canonical::encode($struct->payload()),
        'content_hash' => $struct->contentHash(),
        'signing_bytes_sha256' => Canonical::sha256Hex($struct->signingBytes()),
        'signer_seed' => $builder->seedHex($seedN),
        'signer_pubkey' => $builder->kp($seedN)['public_hex'],
        'signature' => $struct->signWith($builder->seedHex($seedN)),
    ];
}

$out = [
    '_catatan' => 'Vektor emas DWallet. JANGAN diedit manual — kalau byte berubah, seluruh signature yang pernah terbit tak lagi dapat diverifikasi. Regenerasi lewat `php tests/Fixtures/wallet/generate.php`, dan hanya bersamaan kenaikan schema_version.',
    'tag' => bin2hex(DomainSeparation::TAG),
    'network_id' => DomainSeparation::NETWORK_ID,
    'schema_version' => DomainSeparation::SCHEMA_VERSION,
    'canonical_vectors' => $canonicalVectors,
    'sign_vector' => [
        'seed' => $signSeed,
        'pubkey' => $builder->kp(99)['public_hex'],
        'signing_bytes_sha256' => Canonical::sha256Hex($signBytes),
        'signature' => Canonical::sign($signBytes, $signSeed),
    ],
    'struct_vectors' => $structVectors,
];

file_put_contents(
    __DIR__.'/golden-vectors.json',
    json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE)."\n"
);

echo 'ok: '.count($structVectors)." struct\n";
