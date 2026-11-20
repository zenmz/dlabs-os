<?php

namespace Tests\Feature\Http;

use App\Licensing\Capability;
use App\Licensing\Cert\OperationalSignerCert;
use App\Licensing\Store\CertResolver;
use Illuminate\Foundation\Testing\RefreshDatabase;
use InvalidArgumentException;
use Tests\TestCase;

/** The Capability enum is closed; the gate must sit at the entry points (form and cert constructor), not at verification. */
class CapabilityValidationTest extends TestCase
{
    use RefreshDatabase;

    public function test_signing_request_rejects_capability_outside_enum(): void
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

    public function test_signing_request_accepts_canonical_capability(): void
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

    // The gate lives in the cert constructor because the CLI ceremony builds the struct directly, bypassing the form.
    public function test_cert_constructor_rejects_capability_outside_enum(): void
    {
        $this->expectException(InvalidArgumentException::class);

        new OperationalSignerCert(
            networkId: 'dlabsos-production-v1', certId: '#OSC-X', holderPubkey: str_repeat('aa', 32),
            capabilities: ['issue'], productScope: ['*'], quota: null,
            notBefore: 0, notAfter: 9999999999, rootEpoch: 1, rootSignatures: [],
        );
    }

    // The read path must not blow up: a stored legacy defective cert is treated as unknown (fail-closed).
    public function test_read_path_treats_defective_cert_as_unknown(): void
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

    // `allowed_kinds` is a closed enum too; a bogus kind would yield a validly signed ResellerCert that can never issue a license.
    public function test_reseller_request_rejects_kind_outside_list(): void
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

    /** A cert type outside the three known ones must be rejected before anything is generated. */
    public function test_request_rejects_unknown_cert_type(): void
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
