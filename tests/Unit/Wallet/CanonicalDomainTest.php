<?php

namespace Tests\Unit\Wallet;

use App\Support\Canonical;
use App\Wallet\DomainSeparation;
use PHPUnit\Framework\TestCase;
use Tests\Unit\Wallet\Concerns\GeneratesTestKeys;

/**
 * Gate F0 (docs/10-planning/70-dwallet/05-design-invariants.md §4): byte kanonik
 * stabil, domain separation berlaku, dan satu bit yang berubah membuat verify
 * gagal.
 *
 * Ini test yang paling membosankan di seluruh klaster dan sekaligus yang paling
 * mahal kalau tidak ada: kalau encoding bergeser di kemudian hari, seluruh
 * signature yang pernah terbit tak lagi dapat diverifikasi — dan gejalanya baru
 * muncul di node orang lain, berbulan-bulan kemudian.
 */
class CanonicalDomainTest extends TestCase
{
    use GeneratesTestKeys;

    private function vectors(): array
    {
        return json_decode(
            file_get_contents(dirname(__DIR__, 2).'/Fixtures/wallet/golden-vectors.json'),
            true,
        );
    }

    public function test_canonical_encoding_cocok_vektor_emas(): void
    {
        foreach ($this->vectors()['canonical_vectors'] as $name => $case) {
            $canonical = Canonical::encode($case['payload']);

            $this->assertSame($case['canonical'], $canonical, "canonical encoding drift: {$name}");
            $this->assertSame($case['sha256_hex'], Canonical::sha256Hex($canonical), "hash drift: {$name}");
        }
    }

    public function test_tag_dan_network_id_tidak_bergeser(): void
    {
        $vectors = $this->vectors();

        $this->assertSame($vectors['tag'], bin2hex(DomainSeparation::TAG));
        $this->assertSame($vectors['network_id'], DomainSeparation::NETWORK_ID);
        $this->assertSame($vectors['schema_version'], DomainSeparation::SCHEMA_VERSION);
    }

    public function test_tag_diakhiri_null_byte_sebagai_pemisah(): void
    {
        // Tanpa pemisah, "TAG"+"object-type" bisa dibaca sebagai kombinasi lain
        // (mis. tag "AB" + tipe "CD" == tag "ABC" + tipe "D").
        $this->assertStringEndsWith("\0", DomainSeparation::TAG);
    }

    public function test_urutan_key_tidak_memengaruhi_hasil(): void
    {
        $a = Canonical::encode(['z' => 1, 'a' => 2, 'm' => 3]);
        $b = Canonical::encode(['m' => 3, 'a' => 2, 'z' => 1]);

        $this->assertSame($a, $b);
        $this->assertSame('{"a":2,"m":3,"z":1}', $a);
    }

    public function test_null_ditulis_eksplisit_bukan_dihilangkan(): void
    {
        // "field absen" vs "field null" tak boleh ambigu — dua payload berbeda
        // makna tidak boleh menghasilkan byte yang sama.
        $this->assertNotSame(
            Canonical::encode(['a' => 1, 'b' => null]),
            Canonical::encode(['a' => 1]),
        );
        $this->assertSame('{"a":1,"b":null}', Canonical::encode(['a' => 1, 'b' => null]));
    }

    public function test_list_mempertahankan_urutan_posisi(): void
    {
        $this->assertSame('[3,1,2]', Canonical::encode([3, 1, 2]));
        $this->assertNotSame(Canonical::encode([1, 2]), Canonical::encode([2, 1]));
    }

    public function test_sign_vector_cocok_dan_satu_bit_berubah_membuat_verify_gagal(): void
    {
        $vector = $this->vectors()['sign_vector'];

        $signingBytes = Canonical::signingBytes(
            DomainSeparation::TAG,
            DomainSeparation::OBJECT_MEMBERSHIP_CERT,
            ['a' => 1],
        );

        $this->assertSame($vector['signing_bytes_sha256'], Canonical::sha256Hex($signingBytes));
        $this->assertTrue(Canonical::verify($signingBytes, $vector['signature'], $vector['pubkey']));

        $mutated = Canonical::signingBytes(
            DomainSeparation::TAG,
            DomainSeparation::OBJECT_MEMBERSHIP_CERT,
            ['a' => 2],
        );

        $this->assertFalse(
            Canonical::verify($mutated, $vector['signature'], $vector['pubkey']),
            'payload berubah tapi signature lama masih diterima — domain hash tidak mengikat isi'
        );
    }

    public function test_float_ditolak_canonical_encoding(): void
    {
        $this->expectExceptionMessage('Tipe nilai tidak didukung canonical encoding');

        Canonical::encode(['fine_mg' => 1.5]);
    }
}
