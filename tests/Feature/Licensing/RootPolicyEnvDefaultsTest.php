<?php

namespace Tests\Feature\Licensing;

use Tests\TestCase;

class RootPolicyEnvDefaultsTest extends TestCase
{
    // `${VAR:-}` in docker-compose sets an empty string; run against the REAL config file, since overrides would hide the emptiness.
    public function test_empty_env_falls_back_to_default_not_zero(): void
    {
        $asli = [
            'LICENSING_ROOT_EPOCH' => getenv('LICENSING_ROOT_EPOCH'),
            'LICENSING_ROOT_THRESHOLD' => getenv('LICENSING_ROOT_THRESHOLD'),
            'LICENSING_ROOT_VALID_UNTIL' => getenv('LICENSING_ROOT_VALID_UNTIL'),
            'LICENSING_ROOT_KEYS' => getenv('LICENSING_ROOT_KEYS'),
        ];

        try {
            foreach (array_keys($asli) as $kunci) {
                putenv("{$kunci}=");
            }

            $cfg = require base_path('config/licensing.php');
            $policy = $cfg['root_policy'];

            $this->assertSame(1, $policy['epoch']);
            $this->assertSame(2, $policy['threshold']);
            $this->assertNull($policy['valid_until'], 'valid_until 0 means the policy is already expired');
            $this->assertSame([], $policy['root_keys']);
        } finally {
            foreach ($asli as $kunci => $nilai) {
                $nilai === false ? putenv($kunci) : putenv("{$kunci}={$nilai}");
            }
        }
    }

    public function test_root_keys_from_env_json_are_read(): void
    {
        $asli = getenv('LICENSING_ROOT_KEYS');
        $pubkey = str_repeat('ab', 32);

        try {
            putenv('LICENSING_ROOT_KEYS='.json_encode([['key_id' => 'root-a', 'pubkey' => $pubkey]]));

            $cfg = require base_path('config/licensing.php');

            $this->assertSame([['key_id' => 'root-a', 'pubkey' => $pubkey]], $cfg['root_policy']['root_keys']);
        } finally {
            $asli === false ? putenv('LICENSING_ROOT_KEYS') : putenv("LICENSING_ROOT_KEYS={$asli}");
        }
    }

    /** Broken JSON must become `[]` (fail-closed), not blow up at boot. */
    public function test_root_keys_broken_json_becomes_empty(): void
    {
        $asli = getenv('LICENSING_ROOT_KEYS');

        try {
            putenv('LICENSING_ROOT_KEYS={bukan json');

            $cfg = require base_path('config/licensing.php');

            $this->assertSame([], $cfg['root_policy']['root_keys']);
        } finally {
            $asli === false ? putenv('LICENSING_ROOT_KEYS') : putenv("LICENSING_ROOT_KEYS={$asli}");
        }
    }
}
