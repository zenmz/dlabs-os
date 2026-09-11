<?php

namespace Tests\Unit\Licensing;

use App\Licensing\Canonical;
use App\Licensing\Cert\RootPolicy;
use App\Licensing\Cert\RootRotation;
use App\Licensing\Cert\SignerEndpointBinding;
use App\Licensing\Verifier\ChainVerifier;
use PHPUnit\Framework\TestCase;
use Tests\Unit\Licensing\Concerns\GeneratesTestKeys;

/** Gate G1: root threshold verification, root rotation dual-threshold, SignerEndpointBinding two-signature. */
class TrustChainTest extends TestCase
{
    use GeneratesTestKeys;

    private function rootPolicy(int $epoch, array $keySeeds, int $threshold): RootPolicy
    {
        return new RootPolicy(
            networkId: 'dlabsos-production-v1',
            epoch: $epoch,
            rootKeys: array_map(
                fn (int $n) => ['key_id' => "r{$n}", 'pubkey' => $this->keypair($n)['public_hex']],
                $keySeeds,
            ),
            threshold: $threshold,
            validFrom: 1000,
            validUntil: null,
        );
    }

    public function test_threshold_2_of_3_lulus_dengan_2_signature_valid(): void
    {
        $policy = $this->rootPolicy(1, [1, 2, 3], 2);
        $bytes = $policy->signingBytes(); // dipakai sbg contoh payload signed generik

        $signatures = [
            ['key_id' => 'r1', 'signature' => Canonical::sign($bytes, $this->seed(1))],
            ['key_id' => 'r2', 'signature' => Canonical::sign($bytes, $this->seed(2))],
        ];

        $this->assertTrue($policy->verifyThresholdSignatures($signatures, $bytes));
    }

    public function test_threshold_gagal_dengan_1_signature_di_bawah_ambang(): void
    {
        $policy = $this->rootPolicy(1, [1, 2, 3], 2);
        $bytes = $policy->signingBytes();

        $signatures = [
            ['key_id' => 'r1', 'signature' => Canonical::sign($bytes, $this->seed(1))],
        ];

        $this->assertFalse($policy->verifyThresholdSignatures($signatures, $bytes));
    }

    public function test_signature_duplikat_key_id_sama_tak_dihitung_dua_kali(): void
    {
        $policy = $this->rootPolicy(1, [1, 2, 3], 2);
        $bytes = $policy->signingBytes();
        $sig1 = Canonical::sign($bytes, $this->seed(1));

        $signatures = [
            ['key_id' => 'r1', 'signature' => $sig1],
            ['key_id' => 'r1', 'signature' => $sig1],
        ];

        $this->assertFalse($policy->verifyThresholdSignatures($signatures, $bytes));
    }

    public function test_signature_dari_key_di_luar_root_keys_diabaikan(): void
    {
        $policy = $this->rootPolicy(1, [1, 2, 3], 2);
        $bytes = $policy->signingBytes();
        $outsider = Canonical::sign($bytes, $this->seed(99));

        $signatures = [
            ['key_id' => 'r1', 'signature' => Canonical::sign($bytes, $this->seed(1))],
            ['key_id' => 'outsider', 'signature' => $outsider],
        ];

        $this->assertFalse($policy->verifyThresholdSignatures($signatures, $bytes));
    }

    public function test_threshold_nol_tidak_lolos_tanpa_signature(): void
    {
        // Guard fail-open: threshold<1 -> `count(...) >= 0` selalu true = lolos
        // tanpa signature apa pun. Harus ditolak.
        $policy = $this->rootPolicy(1, [1, 2, 3], 0);
        $bytes = $policy->signingBytes();

        $this->assertFalse($policy->verifyThresholdSignatures([], $bytes));
    }

    public function test_dua_key_id_beda_pubkey_sama_tak_penuhi_threshold(): void
    {
        // rootKeys korup: dua key_id berbeda tapi pubkey SAMA. Satu private key
        // tak boleh memenuhi threshold 2-of-N. Dedup per-pubkey mencegahnya.
        $policy = new RootPolicy(
            networkId: 'dlabsos-production-v1',
            epoch: 1,
            rootKeys: [
                ['key_id' => 'rA', 'pubkey' => $this->keypair(1)['public_hex']],
                ['key_id' => 'rB', 'pubkey' => $this->keypair(1)['public_hex']],
            ],
            threshold: 2,
            validFrom: 1000,
            validUntil: null,
        );
        $bytes = $policy->signingBytes();
        $sig = Canonical::sign($bytes, $this->seed(1));

        $signatures = [
            ['key_id' => 'rA', 'signature' => $sig],
            ['key_id' => 'rB', 'signature' => $sig],
        ];

        // 2 key_id valid, tapi pubkey sama -> dihitung 1 -> di bawah threshold 2.
        $this->assertFalse($policy->verifyThresholdSignatures($signatures, $bytes));
    }

    public function test_root_rotation_dual_threshold_lulus(): void
    {
        $oldPolicy = $this->rootPolicy(1, [1, 2, 3], 2);
        $newPolicy = $this->rootPolicy(2, [4, 5, 6], 2);

        $rotation = new RootRotation(
            networkId: 'dlabsos-production-v1',
            oldPolicyHash: $oldPolicy->contentHash(),
            newPolicy: $newPolicy,
            oldRootSignatures: [],
            newRootSignatures: [],
        );
        $bytes = $rotation->signingBytes();

        $rotation = new RootRotation(
            networkId: 'dlabsos-production-v1',
            oldPolicyHash: $oldPolicy->contentHash(),
            newPolicy: $newPolicy,
            oldRootSignatures: [
                ['key_id' => 'r1', 'signature' => Canonical::sign($bytes, $this->seed(1))],
                ['key_id' => 'r2', 'signature' => Canonical::sign($bytes, $this->seed(2))],
            ],
            newRootSignatures: [
                ['key_id' => 'r4', 'signature' => Canonical::sign($bytes, $this->seed(4))],
                ['key_id' => 'r5', 'signature' => Canonical::sign($bytes, $this->seed(5))],
            ],
        );

        $this->assertTrue(ChainVerifier::verifyRootRotation($oldPolicy, $rotation));
    }

    public function test_root_rotation_gagal_jika_hanya_root_lama_menandatangani(): void
    {
        $oldPolicy = $this->rootPolicy(1, [1, 2, 3], 2);
        $newPolicy = $this->rootPolicy(2, [4, 5, 6], 2);

        $rotationForBytes = new RootRotation(
            'dlabsos-production-v1', $oldPolicy->contentHash(), $newPolicy, [], [],
        );
        $bytes = $rotationForBytes->signingBytes();

        $rotation = new RootRotation(
            networkId: 'dlabsos-production-v1',
            oldPolicyHash: $oldPolicy->contentHash(),
            newPolicy: $newPolicy,
            oldRootSignatures: [
                ['key_id' => 'r1', 'signature' => Canonical::sign($bytes, $this->seed(1))],
                ['key_id' => 'r2', 'signature' => Canonical::sign($bytes, $this->seed(2))],
            ],
            newRootSignatures: [], // root baru TIDAK menandatangani
        );

        $this->assertFalse(ChainVerifier::verifyRootRotation($oldPolicy, $rotation));
    }

    public function test_root_rotation_gagal_jika_epoch_baru_bukan_lanjutan(): void
    {
        $oldPolicy = $this->rootPolicy(1, [1, 2, 3], 2);
        $wrongEpochPolicy = $this->rootPolicy(5, [4, 5, 6], 2); // seharusnya epoch 2

        $rotation = new RootRotation('dlabsos-production-v1', $oldPolicy->contentHash(), $wrongEpochPolicy, [], []);

        $this->assertFalse(ChainVerifier::verifyRootRotation($oldPolicy, $rotation));
    }

    /**
     * Opsi (a) (lihat docblock `SignerEndpointBinding`) — cuma
     * `signature_by_signer_key` yang diverifikasi — `signature_by_endpoint_key`
     * boleh absen (endpoint key hidup di daemon Rust, tak ada jalur runtime
     * PHP menghasilkannya) tanpa membuat binding invalid.
     */
    public function test_signer_endpoint_binding_valid_dgn_signature_signer_key_saja(): void
    {
        $signer = $this->keypair(20);
        $endpoint = $this->keypair(21);

        $template = new SignerEndpointBinding(
            networkId: 'dlabsos-production-v1', bindingId: 'bind-1', signerCertId: 'cert-1',
            signerPubkey: $signer['public_hex'], endpointId: $endpoint['public_hex'],
            encryptionPubkey: str_repeat('ab', 32), bindingSequence: 1,
            notBefore: 1000, notAfter: 999999999,
            signatureBySignerKey: '',
        );
        $bytes = $template->signingBytes();

        $binding = new SignerEndpointBinding(
            networkId: 'dlabsos-production-v1', bindingId: 'bind-1', signerCertId: 'cert-1',
            signerPubkey: $signer['public_hex'], endpointId: $endpoint['public_hex'],
            encryptionPubkey: str_repeat('ab', 32), bindingSequence: 1,
            notBefore: 1000, notAfter: 999999999,
            signatureBySignerKey: Canonical::sign($bytes, $this->seed(20)),
        );

        $this->assertNull($binding->signatureByEndpointKey);
        $this->assertTrue($binding->isFullyValid());
    }

    /** `signature_by_endpoint_key`, kalau diisi (kompat wire lama), TIDAK memengaruhi hasil verifikasi — cuma signer key yang menentukan. */
    public function test_signer_endpoint_binding_endpoint_key_signature_dipalsukan_tetap_valid(): void
    {
        $signer = $this->keypair(20);
        $endpoint = $this->keypair(21);
        $attacker = $this->keypair(22);

        $template = new SignerEndpointBinding(
            'dlabsos-production-v1', 'bind-1', 'cert-1', $signer['public_hex'], $endpoint['public_hex'],
            str_repeat('ab', 32), 1, 1000, 999999999, '',
        );
        $bytes = $template->signingBytes();

        // signature_by_endpoint_key diisi signature dari key PENYERANG -- tak lagi diverifikasi, jadi tak menggagalkan binding.
        $binding = new SignerEndpointBinding(
            networkId: 'dlabsos-production-v1', bindingId: 'bind-1', signerCertId: 'cert-1',
            signerPubkey: $signer['public_hex'], endpointId: $endpoint['public_hex'],
            encryptionPubkey: str_repeat('ab', 32), bindingSequence: 1,
            notBefore: 1000, notAfter: 999999999,
            signatureBySignerKey: Canonical::sign($bytes, $this->seed(20)),
            signatureByEndpointKey: Canonical::sign($bytes, $this->seed(22)),
        );

        $this->assertTrue($binding->isFullyValid());
    }

    public function test_signer_endpoint_binding_gagal_kalau_signature_signer_key_dipalsukan(): void
    {
        $signer = $this->keypair(20);
        $endpoint = $this->keypair(21);
        $attacker = $this->keypair(22);

        $template = new SignerEndpointBinding(
            'dlabsos-production-v1', 'bind-1', 'cert-1', $signer['public_hex'], $endpoint['public_hex'],
            str_repeat('ab', 32), 1, 1000, 999999999, '',
        );
        $bytes = $template->signingBytes();

        $binding = new SignerEndpointBinding(
            networkId: 'dlabsos-production-v1', bindingId: 'bind-1', signerCertId: 'cert-1',
            signerPubkey: $signer['public_hex'], endpointId: $endpoint['public_hex'],
            encryptionPubkey: str_repeat('ab', 32), bindingSequence: 1,
            notBefore: 1000, notAfter: 999999999,
            signatureBySignerKey: Canonical::sign($bytes, $this->seed(22)), // ditandatangani key PENYERANG, bukan signer_pubkey
        );

        $this->assertFalse($binding->isFullyValid());
    }
}
