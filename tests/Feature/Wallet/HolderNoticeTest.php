<?php

namespace Tests\Feature\Wallet;

use App\Services\P2pService;
use App\Wallet\Holder\HolderNoticeChannel;
use App\Wallet\Holder\HolderNoticeDispatcher;
use App\Wallet\Store\Models\NoticeChannelRecord;
use DLabs\DWalletIssuerKit\Issuance\KeyRotationService;
use Illuminate\Foundation\Testing\RefreshDatabase;
use InvalidArgumentException;
use Tests\Feature\Wallet\Concerns\BuildsIssuanceScenario;
use Tests\TestCase;

/**
 * Utang audit **A4**: `HolderNoticeChannel::NOTIFIABLE_EVENTS` punya **nol
 * pembaca** — daftar "peristiwa yang wajib memicu notice" ada lengkap dengan
 * alasan tiap entrinya, dan tak satu pun notice pernah terkirim.
 *
 * Yang diuji di sini bukan cuma "dispatcher bisa mengirim", tapi bahwa
 * peristiwa yang PUNYA sumber hari ini benar-benar dipicu dari jalur
 * eksekusinya — dan bahwa daftar yang belum bersumber dinyatakan terang-terangan
 * beserta fasenya, pola yang sama dengan `NotEnforcedRulesTest`.
 */
class HolderNoticeTest extends TestCase
{
    use BuildsIssuanceScenario, RefreshDatabase;

    protected function setUp(): void
    {
        parent::setUp();
        $this->bootIssuance();
    }

    public function test_rotasi_kunci_memicu_notice_ke_kanal_terdaftar(): void
    {
        $receipt = $this->registerHappyPath();
        $this->daftarkanKanal($receipt->accountId);

        $terkirim = [];
        $p2p = $this->p2pPalsu($terkirim);

        (new KeyRotationService('issuer_a', $this->issuerSeed, new HolderNoticeDispatcher($p2p)))
            ->rotate($receipt->accountId, str_repeat('ab', 32), 'sig-master', time());

        $this->assertCount(1, $terkirim);
        $this->assertSame('endpoint_hp_kedua', $terkirim[0]['recipient']);
        $this->assertSame('key_rotated', $terkirim[0]['payload']['event']);
    }

    public function test_rotasi_tetap_berhasil_walau_notice_gagal_terkirim(): void
    {
        $receipt = $this->registerHappyPath();
        $this->daftarkanKanal($receipt->accountId);

        $p2p = new class extends P2pService
        {
            public function __construct() {}

            public function mailboxSend(string $recipient, string $app, string $type, string $id, array|string $payload): void
            {
                throw new \RuntimeException('daemon P2P mati');
            }
        };

        // Rotasi yang sudah commit tidak boleh dibatalkan karena daemon mati —
        // kunci lama sudah retired di DB, dan "membatalkannya" berarti dua
        // spend key aktif atau nol. Yang dijaga adalah kegagalannya terlihat
        // (log), bukan operasinya digagalkan.
        $binding = (new KeyRotationService('issuer_a', $this->issuerSeed, new HolderNoticeDispatcher($p2p)))
            ->rotate($receipt->accountId, str_repeat('ab', 32), 'sig-master', time());

        $this->assertSame(2, $binding->keyVersion);
    }

    public function test_kanal_tanpa_transport_tidak_dihitung_terkirim(): void
    {
        $receipt = $this->registerHappyPath();

        NoticeChannelRecord::query()->create([
            'channel_id' => 'channel_email',
            'account_id' => $receipt->accountId,
            'channel_type' => HolderNoticeChannel::TYPE_EMAIL,
            'destination_ref' => 'budi@example.test',
            'registered_at' => time(),
            'registration_signature' => 'sig',
        ]);

        $terkirim = [];

        // Instalasi ini tak punya pengirim email. Melaporkannya "terkirim" akan
        // membuat holder mengira ia akan diberi tahu — dan justru pada
        // peristiwa yang paling perlu diketahuinya.
        $jumlah = (new HolderNoticeDispatcher($this->p2pPalsu($terkirim)))
            ->notify($receipt->accountId, 'key_rotated', [], time());

        $this->assertSame(0, $jumlah);
        $this->assertSame([], $terkirim);
    }

    public function test_peristiwa_di_luar_daftar_melempar_bukan_terkirim_diam_diam(): void
    {
        $terkirim = [];

        $this->expectException(InvalidArgumentException::class);

        (new HolderNoticeDispatcher($this->p2pPalsu($terkirim)))
            ->notify('account_x', 'kunci_dirotasi', [], time());
    }

    public function test_tiap_peristiwa_notifiable_punya_sumber_atau_dinyatakan_menunggu_fase(): void
    {
        $bersumber = HolderNoticeDispatcher::SOURCED_EVENTS;
        $menunggu = array_keys(HolderNoticeDispatcher::PENDING_SOURCES);

        // Penjaga dua arah, sama seperti `NotEnforcedRulesTest`: peristiwa baru
        // yang ditambahkan tanpa dinyatakan akan memerahkan test ini, dan
        // begitu pula peristiwa yang diam-diam kehilangan pemanggilnya.
        $this->assertEqualsCanonicalizing(
            HolderNoticeChannel::NOTIFIABLE_EVENTS,
            array_merge($bersumber, $menunggu),
            'setiap peristiwa wajib punya sumber (SOURCED_EVENTS) atau fase penutupnya (PENDING_SOURCES)',
        );

        $this->assertSame([], array_intersect($bersumber, $menunggu), 'satu peristiwa tak boleh dua-duanya');

        // PACKAGE_SOURCES cuma menerangkan DI MANA sumbernya, jadi isinya wajib
        // bagian dari yang bersumber — kalau ia menyebut peristiwa di luar itu,
        // pelonggaran di penjaga bawah berlaku untuk sesuatu yang tak dijaga.
        $this->assertSame(
            [],
            array_diff(array_keys(HolderNoticeDispatcher::PACKAGE_SOURCES), $bersumber),
            'PACKAGE_SOURCES menyebut peristiwa yang tak ada di SOURCED_EVENTS',
        );

        foreach (HolderNoticeDispatcher::PENDING_SOURCES as $event => $fase) {
            $this->assertMatchesRegularExpression('/F\d/', $fase, "peristiwa {$event} tak menyebut fase penutupnya");
        }
    }

    public function test_peristiwa_bersumber_benar_benar_dipanggil_di_jalur_eksekusi(): void
    {
        // Penjaga STRUKTURAL, bukan janji: tiap peristiwa "bersumber" harus
        // muncul sebagai argumen `notify(...)` di kode produksi. Inilah bentuk
        // pemeriksaan yang tak ada saat A1–A5 lahir — mekanisme lengkap dengan
        // ujinya sendiri, tanpa satu pun pemanggil di jalur yang berjalan.
        $tanpaPemanggil = [];

        foreach (HolderNoticeDispatcher::SOURCED_EVENTS as $event) {
            $slug = HolderNoticeDispatcher::PACKAGE_SOURCES[$event] ?? null;

            // Peristiwa yang pemanggilnya milik paket hanya bisa dituntut kalau
            // paketnya memang terpasang. Yang TIDAK dilonggarkan: begitu paketnya
            // ada, pemanggilnya wajib ada — instalasi core murni melewatinya,
            // instalasi yang memasangnya tetap dijaga penuh.
            if ($slug !== null && ! $this->paketTerpasang($slug)) {
                continue;
            }

            if ($this->berkasYangMenyebut($event) === []) {
                $tanpaPemanggil[] = $event;
            }
        }

        $this->assertSame([], $tanpaPemanggil, 'peristiwa tanpa pemanggil di jalur eksekusi: '.implode(', ', $tanpaPemanggil));
    }

    public function test_penjaga_pemanggil_itu_sendiri_bisa_merah(): void
    {
        // Penjaga di atas cuma berguna kalau ia bisa gagal. Peristiwa karangan
        // yang memang tak dipanggil siapa pun harus menghasilkan daftar kosong —
        // kalau tidak, penjaganya menemukan "pemanggil" di mana-mana dan
        // hijaunya tak berarti apa-apa.
        $this->assertSame([], $this->berkasYangMenyebut('peristiwa_yang_tak_pernah_ada'));
        $this->assertNotSame([], $this->berkasYangMenyebut('key_rotated'));
    }

    private function paketTerpasang(string $slug): bool
    {
        foreach (glob(base_path('plugins/*/manifest.json')) ?: [] as $path) {
            $manifest = json_decode((string) @file_get_contents($path), true);

            if (is_array($manifest) && ($manifest['slug'] ?? null) === $slug) {
                return true;
            }
        }

        return false;
    }

    /**
     * Berkas kode produksi yang memanggil `notify()` DENGAN peristiwa ini.
     *
     * Dicocokkan ke bentuk pemanggilannya, bukan ke kemunculan namanya di mana
     * pun: `'key_rotated'` juga muncul sebagai konstanta
     * `DirectoryEventRecord::TYPE_KEY_ROTATED`, dan penjaga yang cuma mencari
     * string akan hijau selamanya walau tak ada satu pun notice yang terkirim —
     * persis kelas cacat A4 yang sedang ditutup, lolos lewat penjaganya sendiri.
     *
     * @return list<string>
     */
    private function berkasYangMenyebut(string $event): array
    {
        $deklarasi = ['HolderNoticeDispatcher.php', 'HolderNoticeChannel.php'];
        $ditemukan = [];

        $berkas = array_merge(
            $this->berkasPhp(base_path('app')),
            $this->berkasPhp(base_path('plugins')),
            $this->berkasPhp(base_path('packages/dwallet-issuer-kit/src')),
        );

        foreach ($berkas as $path) {
            foreach ($deklarasi as $dikecualikan) {
                if (str_ends_with($path, $dikecualikan)) {
                    continue 2;
                }
            }

            $isi = (string) file_get_contents($path);

            if (preg_match('/notify\(\s*[^;]{0,240}\Q\''.$event.'\'\E/s', $isi) === 1) {
                $ditemukan[] = $path;
            }
        }

        return $ditemukan;
    }

    /** @return list<string> */
    private function berkasPhp(string $dir): array
    {
        $out = [];

        foreach (new \RecursiveIteratorIterator(new \RecursiveDirectoryIterator($dir)) as $file) {
            if ($file->isFile() && $file->getExtension() === 'php') {
                $out[] = $file->getPathname();
            }
        }

        return $out;
    }

    private function daftarkanKanal(string $accountId): void
    {
        NoticeChannelRecord::query()->create([
            'channel_id' => 'channel_1',
            'account_id' => $accountId,
            'channel_type' => HolderNoticeChannel::TYPE_PUSH_SECOND_FACTOR,
            'destination_ref' => 'endpoint_hp_kedua',
            'registered_at' => time(),
            'registration_signature' => 'sig',
        ]);
    }

    private function p2pPalsu(array &$terkirim): P2pService
    {
        return new class($terkirim) extends P2pService
        {
            public function __construct(private array &$terkirim) {}

            public function mailboxSend(string $recipient, string $app, string $type, string $id, array|string $payload): void
            {
                $this->terkirim[] = ['recipient' => $recipient, 'app' => $app, 'type' => $type, 'id' => $id, 'payload' => $payload];
            }
        };
    }
}
