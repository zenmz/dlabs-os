<?php

namespace Tests\Unit\Licensing;

use App\Licensing\Capability;
use App\Licensing\Store\CertResolver;
use DLabs\DMarketLicensingKit\Issuance\CertFieldSpec;
use InvalidArgumentException;
use PHPUnit\Framework\Attributes\DataProvider;
use PHPUnit\Framework\TestCase;

/**
 * `CertResolver::instantiate()` mengindeks `$c['quota']`,
 * `$c['display_name_hash']`, `$c['max_subscription_days']` LANGSUNG tanpa `??`.
 * Artinya key yang hilang dari bag bukan berarti "default null" — ia
 * "Undefined array key" saat cert dibangun, di tengah ceremony, setelah root
 * share sudah dibuka. Test ini mengunci invariant itu di sisi yang murah.
 */
class CertFieldSpecTest extends TestCase
{
    /**
     * Key yang WAJIB ada di payload tiap tipe cert supaya
     * `CertResolver::instantiate()` tak meledak. Diturunkan dengan membaca
     * konstruktor tiap cert — kalau ada field baru ditambahkan di sana,
     * test ini yang pertama berteriak.
     */
    public static function requiredKeysProvider(): array
    {
        return [
            'operational-signer' => [CertResolver::TYPE_OPERATIONAL_SIGNER, ['capabilities', 'quota']],
            'reseller' => [CertResolver::TYPE_RESELLER, [
                'display_name_hash', 'allowed_kinds', 'max_subscription_days', 'base_quota', 'reseller_agreement_hash',
            ]],
            'release-signer' => [CertResolver::TYPE_RELEASE_SIGNER, []],
        ];
    }

    #[DataProvider('requiredKeysProvider')]
    public function test_build_selalu_mengeluarkan_semua_key_tipe_walau_input_minimal(string $certType, array $requiredKeys): void
    {
        // Sengaja HANYA field wajib — yang nullable tidak dikirim sama sekali,
        // meniru form yang membiarkan isian opsional kosong.
        $minimal = match ($certType) {
            CertResolver::TYPE_OPERATIONAL_SIGNER => ['capabilities' => [Capability::LicenseIssue->value]],
            CertResolver::TYPE_RESELLER => [
                'allowed_kinds' => ['lifetime'],
                'base_quota' => 10,
                'reseller_agreement_hash' => str_repeat('a', 64),
            ],
            default => [],
        };

        $built = CertFieldSpec::build($certType, $minimal);

        foreach ($requiredKeys as $key) {
            $this->assertArrayHasKey($key, $built, "cert_type {$certType}: key \"{$key}\" hilang — instantiate() akan meledak.");
        }
    }

    public function test_build_meneruskan_nilai_opsional_yang_diisi(): void
    {
        $built = CertFieldSpec::build(CertResolver::TYPE_RESELLER, [
            'allowed_kinds' => ['subscription'],
            'base_quota' => 5,
            'reseller_agreement_hash' => 'hash',
            'max_subscription_days' => 365,
            'display_name_hash' => 'nama',
        ]);

        $this->assertSame(365, $built['max_subscription_days']);
        $this->assertSame('nama', $built['display_name_hash']);
    }

    public function test_build_menolak_cert_type_tak_dikenal(): void
    {
        $this->expectException(InvalidArgumentException::class);

        CertFieldSpec::build('cert-karangan', []);
    }

    public function test_rules_menolak_cert_type_tak_dikenal(): void
    {
        $this->expectException(InvalidArgumentException::class);

        CertFieldSpec::rules('cert-karangan');
    }

    public function test_release_signer_tak_punya_field_tambahan(): void
    {
        $this->assertSame([], CertFieldSpec::rules(CertResolver::TYPE_RELEASE_SIGNER));
        $this->assertSame([], CertFieldSpec::build(CertResolver::TYPE_RELEASE_SIGNER, []));
    }

    public function test_types_mencakup_tiga_tipe_yang_dikenal_cert_resolver(): void
    {
        $this->assertSame([
            CertResolver::TYPE_OPERATIONAL_SIGNER,
            CertResolver::TYPE_RESELLER,
            CertResolver::TYPE_RELEASE_SIGNER,
        ], CertFieldSpec::TYPES);
    }
}
