<?php

namespace Tests\Unit\Wallet;

use App\Licensing\DomainSeparation as DMarketDomain;
use App\Support\Canonical;
use App\Wallet\DomainSeparation as WalletDomain;
use PHPUnit\Framework\TestCase;
use Tests\Unit\Wallet\Concerns\BuildsSampleStructs;

/**
 * Root of trust DWallet dan DMarket **sengaja dua ceremony terpisah, tanpa
 * berbagi kunci** (60-open-questions.md §A). Keduanya memakai primitif encoding
 * yang sama, jadi klaim "domainnya terpisah" gampang sekali diucapkan tanpa
 * pernah dibuktikan — kelas ini yang membuktikannya.
 *
 * Yang diuji bukan bahwa konstantanya berbeda (itu cuma perbandingan string),
 * melainkan bahwa **signature yang sah di satu domain benar-benar GAGAL** di
 * domain lain, dan sebaliknya. Itu bedanya antara pemisahan yang nyata dan
 * pemisahan yang cuma niat.
 */
class CrossDomainRejectionTest extends TestCase
{
    use BuildsSampleStructs;

    public function test_tag_dwallet_dan_dmarket_tidak_sama(): void
    {
        $this->assertNotSame(DMarketDomain::TAG, WalletDomain::TAG);
        $this->assertNotSame(DMarketDomain::NETWORK_ID, WalletDomain::NETWORK_ID);
    }

    public function test_signature_dwallet_gagal_diverifikasi_sebagai_objek_dmarket(): void
    {
        $struct = $this->sampleMembershipCert();
        $seed = $this->seed(41);
        $pubkey = $this->keypair(41)['public_hex'];

        $signature = $struct->signWith($seed);
        $this->assertTrue($struct->signatureValidFor($signature, $pubkey), 'prasyarat: signature sah di domainnya sendiri');

        // Payload yang sama persis, tag DMarket.
        $asDMarket = Canonical::signingBytes(DMarketDomain::TAG, $struct->objectType(), $struct->payload());

        $this->assertFalse(
            Canonical::verify($asDMarket, $signature, $pubkey),
            'signature DWallet diterima sebagai objek DMarket — pemisahan domain bocor'
        );
    }

    public function test_signature_dmarket_gagal_diverifikasi_sebagai_objek_dwallet(): void
    {
        $payload = ['product_id' => 'dlabsos-core', 'epoch' => 1];
        $seed = $this->seed(42);
        $pubkey = $this->keypair(42)['public_hex'];

        $dmarketBytes = Canonical::signingBytes(DMarketDomain::TAG, DMarketDomain::OBJECT_LICENSE_EVENT, $payload);
        $signature = Canonical::sign($dmarketBytes, $seed);
        $this->assertTrue(Canonical::verify($dmarketBytes, $signature, $pubkey), 'prasyarat: signature sah di domainnya sendiri');

        $asWallet = Canonical::signingBytes(WalletDomain::TAG, DMarketDomain::OBJECT_LICENSE_EVENT, $payload);

        $this->assertFalse(
            Canonical::verify($asWallet, $signature, $pubkey),
            'signature DMarket diterima sebagai objek DWallet — pemisahan domain bocor'
        );
    }

    public function test_object_type_yang_ditukar_antar_struct_dwallet_juga_ditolak(): void
    {
        // Ancaman yang lebih halus dari lintas-network: signature untuk satu
        // TIPE objek dipakai ulang sebagai tipe lain di network yang SAMA.
        $struct = $this->sampleWalletBindingCert();
        $seed = $this->seed(43);
        $pubkey = $this->keypair(43)['public_hex'];

        $signature = $struct->signWith($seed);

        $asOtherType = Canonical::signingBytes(
            WalletDomain::TAG,
            WalletDomain::OBJECT_MEMBERSHIP_CERT,
            $struct->payload(),
        );

        $this->assertFalse(
            Canonical::verify($asOtherType, $signature, $pubkey),
            'signature wallet-binding-cert diterima sebagai membership-cert'
        );
    }

    public function test_setiap_struct_f0_punya_object_type_unik(): void
    {
        $types = array_map(fn ($struct) => $struct->objectType(), $this->sampleStructs());

        $this->assertSame(
            count($types),
            count(array_unique($types)),
            'ada dua struct berbagi object_type — signature-nya jadi bisa dipertukarkan'
        );
    }
}
