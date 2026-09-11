<?php

namespace Tests\Feature\Wallet;

use App\Support\Canonical;
use App\Wallet\Holder\RecoveryPolicy;
use App\Wallet\Holder\WalletRegistrationRequest;
use App\Wallet\KeyVault\WalletKeyBundle;
use DLabs\DWalletIssuerKit\Issuance\CrashPoint;
use PDO;
use PHPUnit\Framework\TestCase;

/**
 * "Partial write antara binding dan `account_open` dilarang; keduanya satu
 * issuer transaction" (12-wallet-creation.md §Error dan idempotensi).
 *
 * Dibuktikan dengan **proses sungguhan yang dibunuh SIGKILL** di tengah
 * transaksi, bukan dengan exception yang dilempar dari dalam test. Bedanya
 * menentukan: exception masih menjalankan rollback yang rapi lewat jalur
 * `try/finally` PHP dan destructor, sedangkan yang perlu diuji justru keadaan
 * saat **tidak ada** yang sempat merapikan apa pun — dan hanya di situlah
 * jaminan atomicity benar-benar bersandar pada database, bukan pada kode.
 *
 * Test ini sengaja tidak memakai `RefreshDatabase`: subprocess tak bisa berbagi
 * SQLite in-memory, jadi ia mengelola berkas database sementaranya sendiri.
 */
class IssuanceAtomicityTest extends TestCase
{
    private const int PERCOBAAN = 5;

    private string $dir;

    private string $dbPath;

    protected function setUp(): void
    {
        parent::setUp();
        $this->dir = sys_get_temp_dir().'/dwallet-atomicity-'.bin2hex(random_bytes(6));
        mkdir($this->dir, 0700, true);
        $this->dbPath = $this->dir.'/db.sqlite';
    }

    protected function tearDown(): void
    {
        exec('rm -rf '.escapeshellarg($this->dir));
        parent::tearDown();
    }

    /** `base_path()` tak tersedia: kelas ini PHPUnit polos, tanpa app Laravel yang di-boot. */
    private function repoRoot(): string
    {
        return dirname(__DIR__, 3);
    }

    private function siapkanDatabase(): void
    {
        touch($this->dbPath);
        $this->artisanEnv(['migrate', '--force'], null);
    }

    /** @param  list<string>  $args */
    private function artisanEnv(array $args, ?string $crashPoint): array
    {
        $env = [
            'PATH' => getenv('PATH'),
            'HOME' => getenv('HOME'),
            'APP_ENV' => 'testing',
            'APP_KEY' => 'base64:'.base64_encode(random_bytes(32)),
            'DB_CONNECTION' => 'sqlite',
            'DB_DATABASE' => $this->dbPath,
            'CACHE_STORE' => 'array',
            'SESSION_DRIVER' => 'array',
            'QUEUE_CONNECTION' => 'sync',
        ];

        if ($crashPoint !== null) {
            $env[CrashPoint::ENV_KEY] = $crashPoint;
        }

        $cmd = array_merge([PHP_BINARY, $this->repoRoot().'/artisan'], $args);
        $proc = proc_open($cmd, [1 => ['pipe', 'w'], 2 => ['pipe', 'w']], $pipes, $this->repoRoot(), $env);
        $out = stream_get_contents($pipes[1]);
        $err = stream_get_contents($pipes[2]);
        fclose($pipes[1]);
        fclose($pipes[2]);
        $code = proc_close($proc);

        return ['code' => $code, 'out' => $out, 'err' => $err];
    }

    private function tulisPayload(string $requestId): string
    {
        $bundle = WalletKeyBundle::generate(1_767_400_000);
        $memberSeed = bin2hex(random_bytes(32));
        $keys = $bundle->publicKeys();

        $request = new WalletRegistrationRequest(
            requestId: $requestId,
            poolId: 'pool_koperasi_a',
            memberId: 'member_budi',
            accountId: $bundle->accountId,
            walletMasterPubkey: $keys['wallet_master_pubkey'],
            activeSpendPubkey: $keys['active_spend_pubkey'],
            recoveryPolicyRef: 'recoverypolicy_budi_v1',
            transportEndpointIds: ['endpoint_budi_hp'],
            walletLabel: 'Utama',
            createdAt: 1_767_400_100,
        );

        $policy = new RecoveryPolicy(
            policyId: 'recoverypolicy_budi_v1',
            poolId: 'pool_koperasi_a',
            memberId: 'member_budi',
            accountId: $bundle->accountId,
            guardians: [
                ['member_id' => 'member_rani', 'recovery_ack_pubkey' => Canonical::keypairFromSeed(str_repeat('0', 63).'1')['public_hex']],
                ['member_id' => 'member_dedi', 'recovery_ack_pubkey' => Canonical::keypairFromSeed(str_repeat('0', 63).'2')['public_hex']],
            ],
            guardianQuorum: 2,
            requireIssuerQuorum: true,
            coolingOffHours: 72,
            recoveryKeyEnrolled: true,
            version: 1,
        );

        $payload = [
            'issuer_id' => 'issuer_a',
            'policy_bundle_hash' => str_repeat('b2', 32),
            'now' => 1_767_400_200,
            'request' => $request->payload(),
            'master_signature' => $request->signWith($bundle->masterSeedHex),
            'member_signature' => $request->signWith($memberSeed),
            'recovery_policy' => $policy->payload(),
            'recovery_policy_member_signature' => 'sig-member-policy',
            'endorsement_refs' => ['endorsement_rani', 'endorsement_dedi'],
            'membership' => [
                'member_id' => 'member_budi',
                'pool_id' => 'pool_koperasi_a',
                'member_identity_pubkey' => Canonical::keypairFromSeed($memberSeed)['public_hex'],
                'member_profile_hash' => str_repeat('a1', 32),
                'endorsement_refs' => ['endorsement_rani', 'endorsement_dedi'],
                'valid_from' => 1_767_312_000,
                'status' => 'active',
                'issuer_id' => 'issuer_a',
            ],
        ];

        $path = $this->dir."/{$requestId}.json";
        file_put_contents($path, json_encode($payload));

        return $path;
    }

    private function pdo(): PDO
    {
        return new PDO('sqlite:'.$this->dbPath, null, null, [PDO::ATTR_ERRMODE => PDO::ERRMODE_EXCEPTION]);
    }

    private function hitung(string $tabel): int
    {
        return (int) $this->pdo()->query("SELECT COUNT(*) FROM {$tabel}")->fetchColumn();
    }

    public function test_kontrol_tanpa_titik_mati_barisnya_memang_tertulis(): void
    {
        // WAJIB ada dan wajib dijalankan lebih dulu. Tanpa kontrol ini, test
        // atomicity di bawah bisa hijau karena tak ada yang pernah menulis apa
        // pun — dan "tak pernah ada binding tanpa account_open" terpenuhi
        // dengan sempurna oleh database kosong.
        $this->siapkanDatabase();
        $hasil = $this->artisanEnv(['dwallet:register', $this->tulisPayload('req_kontrol'), '--issuer-seed='.bin2hex(random_bytes(32))], null);

        $this->assertSame(0, $hasil['code'], 'registrasi kontrol gagal: '.$hasil['err']);
        $this->assertSame(1, $this->hitung('dwallet_bindings'));
        $this->assertSame(1, $this->hitung('dwallet_accounts'));
        $this->assertSame(1, $this->hitung('dwallet_ledger_transactions'));
    }

    public function test_proses_dibunuh_setelah_binding_tak_pernah_meninggalkan_keadaan_setengah_jadi(): void
    {
        $this->siapkanDatabase();

        for ($i = 0; $i < self::PERCOBAAN; $i++) {
            $hasil = $this->artisanEnv(
                ['dwallet:register', $this->tulisPayload("req_{$i}"), '--issuer-seed='.bin2hex(random_bytes(32))],
                CrashPoint::AFTER_BINDING,
            );

            $this->assertNotSame(0, $hasil['code'], "percobaan {$i}: proses seharusnya mati, bukan selesai normal");

            $bindings = $this->hitung('dwallet_bindings');
            $accounts = $this->hitung('dwallet_accounts');
            $txs = $this->hitung('dwallet_ledger_transactions');

            // Binding tanpa `account_open` = wallet terdaftar yang tak punya
            // account; `account_open` tanpa binding = account yang tak dimiliki
            // siapa pun. Keduanya tak menimbulkan error di mana pun — mereka
            // cuma ada, diam, sampai seseorang mencoba bertransaksi.
            $this->assertSame(0, $bindings, "percobaan {$i}: binding tertinggal setelah crash");
            $this->assertSame(0, $accounts, "percobaan {$i}: account tertinggal setelah crash");
            $this->assertSame(0, $txs, "percobaan {$i}: transaksi tertinggal setelah crash");
        }
    }

    public function test_jurnal_pending_bertahan_melewati_crash_supaya_retry_tidak_membuat_account_kedua(): void
    {
        $this->siapkanDatabase();
        $payload = $this->tulisPayload('req_jurnal');

        $hasil = $this->artisanEnv(
            ['dwallet:register', $payload, '--issuer-seed='.bin2hex(random_bytes(32))],
            CrashPoint::AFTER_BINDING,
        );
        $this->assertNotSame(0, $hasil['code']);

        // Jurnal WAJIB selamat: ia sengaja di-commit di transaksi TERPISAH
        // sebelum penerbitan. Kalau ia ikut di dalam transaksi penerbitan, ia
        // ikut ter-rollback — dan retry sesudahnya tak menemukan jejak apa pun.
        $this->assertSame(1, $this->hitung('dwallet_registration_journal'));
        $status = $this->pdo()->query('SELECT status FROM dwallet_registration_journal')->fetchColumn();
        $this->assertSame('pending', $status);

        $ulang = $this->artisanEnv(['dwallet:register', $payload, '--issuer-seed='.bin2hex(random_bytes(32))], null);

        $this->assertSame(0, $ulang['code'], 'retry gagal: '.$ulang['err']);
        $this->assertSame(1, $this->hitung('dwallet_registration_journal'));
        $this->assertSame(1, $this->hitung('dwallet_accounts'));
        $this->assertSame(1, $this->hitung('dwallet_bindings'));
    }

    public function test_proses_dibunuh_setelah_account_open_juga_tidak_meninggalkan_apa_pun(): void
    {
        $this->siapkanDatabase();

        $hasil = $this->artisanEnv(
            ['dwallet:register', $this->tulisPayload('req_akhir'), '--issuer-seed='.bin2hex(random_bytes(32))],
            CrashPoint::AFTER_ACCOUNT_OPEN,
        );

        $this->assertNotSame(0, $hasil['code']);
        $this->assertSame(0, $this->hitung('dwallet_bindings'));
        $this->assertSame(0, $this->hitung('dwallet_accounts'));
    }
}
