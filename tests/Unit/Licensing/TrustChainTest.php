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

    public function test_threshold_2_of_3_passes_with_2_valid_signatures(): void
    {
        $policy = $this->rootPolicy(1, [1, 2, 3], 2);
        $bytes = $policy->signingBytes(); // dipakai sbg contoh payload signed generik

        $signatures = [
            ['key_id' => 'r1', 'signature' => Canonical::sign($bytes, $this->seed(1))],
            ['key_id' => 'r2', 'signature' => Canonical::sign($bytes, $this->seed(2))],
        ];

        $this->assertTrue($policy->verifyThresholdSignatures($signatures, $bytes));
    }

    public function test_threshold_fails_with_1_signature_below_the_bar(): void
    {
        $policy = $this->rootPolicy(1, [1, 2, 3], 2);
        $bytes = $policy->signingBytes();

        $signatures = [
            ['key_id' => 'r1', 'signature' => Canonical::sign($bytes, $this->seed(1))],
        ];

        $this->assertFalse($policy->verifyThresholdSignatures($signatures, $bytes));
    }

    public function test_duplicate_signature_with_same_key_id_not_counted_twice(): void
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

    public function test_signature_from_key_outside_root_keys_is_ignored(): void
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

    public function test_zero_threshold_does_not_pass_without_signature(): void
    {
        // Fail-open guard: threshold<1 makes `count(...) >= 0` always true, passing without any signature. Must be rejected.
        $policy = $this->rootPolicy(1, [1, 2, 3], 0);
        $bytes = $policy->signingBytes();

        $this->assertFalse($policy->verifyThresholdSignatures([], $bytes));
    }

    public function test_two_key_ids_with_same_pubkey_do_not_meet_threshold(): void
    {
        // Corrupt rootKeys: two different key_ids with the SAME pubkey. One private key must not satisfy a 2-of-N threshold; per-pubkey dedup prevents it.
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

        // 2 valid key_ids but the same pubkey -> counted as 1 -> below threshold 2.
        $this->assertFalse($policy->verifyThresholdSignatures($signatures, $bytes));
    }

    public function test_root_rotation_dual_threshold_passes(): void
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

    public function test_root_rotation_fails_if_only_old_root_signs(): void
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

    public function test_root_rotation_fails_if_new_epoch_is_not_a_continuation(): void
    {
        $oldPolicy = $this->rootPolicy(1, [1, 2, 3], 2);
        $wrongEpochPolicy = $this->rootPolicy(5, [4, 5, 6], 2); // seharusnya epoch 2

        $rotation = new RootRotation('dlabsos-production-v1', $oldPolicy->contentHash(), $wrongEpochPolicy, [], []);

        $this->assertFalse(ChainVerifier::verifyRootRotation($oldPolicy, $rotation));
    }

    // Option (a): only `signature_by_signer_key` is verified; `signature_by_endpoint_key` may be absent (the endpoint key lives in the Rust daemon).
    public function test_signer_endpoint_binding_valid_with_signer_key_signature_only(): void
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

    /** `signature_by_endpoint_key`, if present (old wire compat), does NOT affect verification; only the signer key decides. */
    public function test_signer_endpoint_binding_forged_endpoint_key_signature_stays_valid(): void
    {
        $signer = $this->keypair(20);
        $endpoint = $this->keypair(21);
        $attacker = $this->keypair(22);

        $template = new SignerEndpointBinding(
            'dlabsos-production-v1', 'bind-1', 'cert-1', $signer['public_hex'], $endpoint['public_hex'],
            str_repeat('ab', 32), 1, 1000, 999999999, '',
        );
        $bytes = $template->signingBytes();

        // signature_by_endpoint_key holds the ATTACKER key's signature -- no longer verified, so it does not fail the binding.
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

    public function test_signer_endpoint_binding_fails_when_signer_key_signature_is_forged(): void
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
