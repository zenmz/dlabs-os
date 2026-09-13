<?php

namespace Tests\Feature\Licensing;

use Tests\TestCase;

class RootPolicyEnvDefaultsTest extends TestCase
{
    /**
     * Env yang HADIR tapi KOSONG tak boleh menyabotase root policy.
     *
     * `docker-compose.yml` meneruskan `${VAR:-}`, yang menyetel variabel jadi string
     * kosong — bukan menghilangkannya. Di situ argumen default `env()` terlewat, dan
     * `(int) ''` = 0: threshold 0 ditolak RootPolicy, sementara `valid_until` 0
     * berarti policy sudah kedaluwarsa sejak epoch Unix. Keduanya gagal dengan cara
     * yang tak menyebut env kosong sebagai penyebabnya.
     *
     * Dijalankan terhadap berkas config NYATA, bukan config yang di-override —
     * override justru membuat uji ini buta terhadap kekosongan yang dijaganya.
     */
    public function test_env_kosong_jatuh_ke_default_bukan_ke_nol(): void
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
            $this->assertNull($policy['valid_until'], 'valid_until 0 berarti policy sudah kedaluwarsa');
            $this->assertSame([], $policy['root_keys']);
        } finally {
            foreach ($asli as $kunci => $nilai) {
                $nilai === false ? putenv($kunci) : putenv("{$kunci}={$nilai}");
            }
        }
    }

    public function test_root_keys_dari_env_json_terbaca(): void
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

    /** JSON rusak wajib jadi `[]` — arah fail-closed, bukan meledak saat boot. */
    public function test_root_keys_json_rusak_jadi_kosong(): void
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
