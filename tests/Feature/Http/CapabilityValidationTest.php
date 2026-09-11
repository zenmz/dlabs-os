<?php

namespace Tests\Feature\Http;

use App\Licensing\Capability;
use App\Licensing\Cert\OperationalSignerCert;
use App\Licensing\Store\CertResolver;
use Illuminate\Foundation\Testing\RefreshDatabase;
use InvalidArgumentException;
use Tests\TestCase;

/**
 * Jalur yang membuat OperationalSignerCert menerima `capabilities` dari form
 * (antrean signing-request `dmarket-ops`) dan dari konstruktor cert langsung
 * (CLI ceremony). Sebelum ini form cuma memvalidasi "array of string", jadi
 * nilai seperti `issue`/`renew` (default form lama) lolos sampai cert ikut
 * ditandatangani root — dan baru ketahuan mandul jauh kemudian, saat verifier
 * fail-closed menolaknya dengan pesan yang sama sekali tak menyebut form.
 *
 * Enum `Capability` TERTUTUP; gerbangnya harus di titik masuk, bukan di ujung.
 * Aturan validasinya sendiri kini tinggal di `CertFieldSpec` (kit) supaya satu
 * rumusan dipakai semua pengaju.
 */
class CapabilityValidationTest extends TestCase
{
    use RefreshDatabase;

    public function test_signing_request_menolak_capability_di_luar_enum(): void
    {
        $this->postJson('/api/plugins/dmarket-ops/requests', [
            'cert_type' => 'operational-signer',
            'cert_id' => '#OSC-CAP',
            'not_before' => 0,
            'not_after' => 9999999999,
            'product_scope' => ['*'],
            'capabilities' => ['issue', 'renew'],
            'passphrase' => 'passphrase-uji-panjang',
        ])->assertStatus(422)->assertJsonValidationErrors(['capabilities.0', 'capabilities.1']);
    }

    public function test_signing_request_menerima_capability_kanonik(): void
    {
        $this->postJson('/api/plugins/dmarket-ops/requests', [
            'cert_type' => 'operational-signer',
            'cert_id' => '#OSC-CAP',
            'not_before' => 0,
            'not_after' => 9999999999,
            'product_scope' => ['*'],
            'capabilities' => [Capability::LicenseIssue->value, Capability::CatalogPublish->value],
            'passphrase' => 'passphrase-uji-panjang',
        ])->assertJsonMissingValidationErrors(['capabilities.0', 'capabilities.1']);
    }

    /**
     * Gerbang sebenarnya ada di konstruktor cert, bukan di form — karena form
     * BUKAN satu-satunya jalan masuk. CLI ceremony (`--payload-file`) membangun
     * struct ini langsung, dan justru jalur itulah yang dipakai di produksi.
     */
    public function test_konstruktor_cert_menolak_capability_di_luar_enum(): void
    {
        $this->expectException(InvalidArgumentException::class);

        new OperationalSignerCert(
            networkId: 'dlabsos-production-v1', certId: '#OSC-X', holderPubkey: str_repeat('aa', 32),
            capabilities: ['issue'], productScope: ['*'], quota: null,
            notBefore: 0, notAfter: 9999999999, rootEpoch: 1, rootSignatures: [],
        );
    }

    /**
     * Jalur BACA tak boleh ikut meledak: node yang terlanjur menyimpan cert lama
     * yang cacat harus memperlakukannya sebagai cert tak dikenal (fail-closed),
     * bukan mati saat membacanya.
     */
    public function test_jalur_baca_memperlakukan_cert_cacat_sebagai_tak_dikenal(): void
    {
        $hasil = CertResolver::buildFromPayload(CertResolver::TYPE_OPERATIONAL_SIGNER, [
            'network_id' => 'dlabsos-production-v1', 'cert_id' => '#OSC-Y',
            'holder_pubkey' => str_repeat('bb', 32), 'capabilities' => ['issue'],
            'product_scope' => ['*'], 'quota' => null, 'not_before' => 0,
            'not_after' => 9999999999, 'root_epoch' => 1, 'root_signatures' => [],
            'schema_version' => 1,
        ]);

        $this->assertNull($hasil);
    }

    /**
     * `allowed_kinds` punya masalah sebentuk: enum tertutup yang dulu cuma
     * divalidasi sebagai "array". Kind ngawur menghasilkan ResellerCert
     * bertanda tangan sah yang tak pernah bisa menerbitkan lisensi apa pun.
     */
    public function test_ajukan_reseller_menolak_kind_di_luar_daftar(): void
    {
        $this->postJson('/api/plugins/dmarket-ops/requests', [
            'cert_type' => 'reseller',
            'cert_id' => '#RSL-CAP',
            'not_before' => 0,
            'not_after' => 9999999999,
            'product_scope' => ['*'],
            'allowed_kinds' => ['selamanya'],
            'base_quota' => 10,
            'reseller_agreement_hash' => str_repeat('a', 64),
            'passphrase' => 'passphrase-uji-panjang',
        ])->assertStatus(422)->assertJsonValidationErrors(['allowed_kinds.0']);
    }

    /** Cert type di luar tiga yang dikenal harus ditolak sebelum apa pun digenerate. */
    public function test_ajukan_menolak_cert_type_tak_dikenal(): void
    {
        $this->postJson('/api/plugins/dmarket-ops/requests', [
            'cert_type' => 'cert-karangan',
            'cert_id' => '#X',
            'not_before' => 0,
            'not_after' => 9999999999,
            'product_scope' => ['*'],
            'passphrase' => 'passphrase-uji-panjang',
        ])->assertStatus(422)->assertJsonValidationErrors(['cert_type']);
    }
}
